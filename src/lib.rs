use std::{
    cell::Cell,
    future::poll_fn,
    hint::unreachable_unchecked,
    pin::Pin,
    ptr::NonNull,
    task::{Context, Poll, Waker},
};

type Status = Poll<()>;

pub fn suspend() -> impl Future<Output = ()> {
    let mut done = false;
    poll_fn(move |_| match std::mem::replace(&mut done, true) {
        false => Poll::Pending,
        true => Poll::Ready(()),
    })
}

// If finished -> should always return Status::Ready;
pub trait Handler<S> {
    fn poll(self: Pin<&mut Self>, state: &mut S) -> Status;
}

pub fn run<'a, S>(state: &mut S, handlers: &mut [Pin<&mut (dyn Handler<S> + 'a)>]) {
    loop {
        let mut done = true;
        for h in handlers.iter_mut() {
            done = h.as_mut().poll(state).is_ready() && done;
        }
        if done {
            break;
        }
    }
}

pub struct StateAccessor<S>(NonNull<Cell<NonNull<S>>>);

enum FutureState<F, Fut> {
    Init(F),
    Future(Fut),
    Done,
}

struct FutureHandler<S, F: FnOnce(StateAccessor<S>) -> Fut, Fut> {
    future: FutureState<F, Fut>,
    state: Cell<NonNull<S>>,
}

impl<S, F, Fut> Handler<S> for FutureHandler<S, F, Fut>
where
    F: Unpin + FnOnce(StateAccessor<S>) -> Fut,
    Fut: Future<Output = ()>,
{
    fn poll(self: Pin<&mut Self>, state: &mut S) -> Status {
        // Safety: only in Init state we will move out init callback. But It's explicitly required for
        // callback to be Unpin
        let this = unsafe { self.get_unchecked_mut() };
        this.state.set(NonNull::from_mut(state));
        let future = match &mut this.future {
            FutureState::Init(_) => {
                std::hint::cold_path();
                let FutureState::Init(init) =
                    std::mem::replace(&mut this.future, FutureState::Done)
                else {
                    // Safety: we are in match branch where it's Init
                    unsafe { unreachable_unchecked() }
                };
                // self is pinned -- address of this.state will be stable
                let future = init(StateAccessor(NonNull::from_ref(&this.state)));
                this.future = FutureState::Future(future);
                let FutureState::Future(f) = &mut this.future else {
                    // Safety: just set above to be Future state
                    unsafe { unreachable_unchecked() }
                };
                f
            }
            FutureState::Future(fut) => fut,
            FutureState::Done => return Poll::Ready(()),
        };
        let mut ctx = Context::from_waker(&Waker::noop());
        // Safety: field of pinned self
        let status = unsafe { Pin::new_unchecked(future) }.poll(&mut ctx);
        if status.is_ready() {
            this.future = FutureState::Done;
        };
        status
    }
}

impl<S> StateAccessor<S> {
    pub fn with_state<R>(&mut self, f: impl FnOnce(&mut S) -> R) -> R {
        // safety: only FutureHandler implementation can create this object
        // by creation, it's guaranteed to be non dangling and correct pointer
        // FutureHandler is private and cannot be unwrapped to access the internal future.
        // Also, callback f cannot store the reference -- there's no risk for it to become dangling
        // in safe code
        f(unsafe { self.0.as_ref().get().as_mut() })
    }
}

pub fn to_handler<S, Fut: Future<Output = ()>>(
    async_callback: impl Unpin + FnOnce(StateAccessor<S>) -> Fut,
) -> impl Handler<S> {
    FutureHandler {
        future: FutureState::Init(async_callback),
        state: Cell::new(NonNull::dangling()),
    }
}
