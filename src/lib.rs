use std::{
    future::poll_fn,
    marker::PhantomData,
    pin::Pin,
    task::{Context, Poll, RawWakerVTable, Waker},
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
            if h.as_mut().poll(state).is_pending() {
                done = false;
            }
        }
        if done {
            break;
        }
    }
}

pub struct StateAccessor<S>(PhantomData<S>);

struct FutureHandler<F>(Option<F>);

const HANLDE_VTABLE: RawWakerVTable = RawWakerVTable::new(
    |_| panic!("Don't clone it!"),
    |_| panic!("Don't wake"),
    |_| panic!("Don't wake"),
    drop,
);

unsafe fn make_waker<S>(state: &mut S) -> Waker {
    unsafe { Waker::new(state as *mut S as *mut () as *const (), &HANLDE_VTABLE) }
}

fn poll_with<F: Future<Output = ()>, S>(f: Pin<&mut F>, state: &mut S) -> Status {
    let waker = unsafe { make_waker(state) };
    let mut ctx = Context::from_waker(&waker);
    f.poll(&mut ctx)
}

impl<S, F> Handler<S> for FutureHandler<F>
where
    F: Future<Output = ()>,
{
    fn poll(self: Pin<&mut Self>, state: &mut S) -> Status {
        let this = unsafe { self.get_unchecked_mut() };
        let Some(fut) = this.0.as_mut() else {
            return Poll::Ready(());
        };
        let f = unsafe { Pin::new_unchecked(fut) };
        let status = poll_with(f, state);
        if status.is_ready() {
            this.0 = None;
        };
        status
    }
}

unsafe fn get_state<'a, S>(ctx: &'a mut Context<'_>) -> &'a mut S {
    assert_eq!(ctx.waker().vtable(), &HANLDE_VTABLE);
    unsafe { &mut *(ctx.waker().data() as *mut () as *mut S) }
}

struct StateAccessFuture<S, F>(Option<F>, PhantomData<S>);

impl<R, S, F> Future for StateAccessFuture<S, F>
where
    F: FnOnce(&mut S) -> R,
{
    type Output = R;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Some(f) = (unsafe { self.get_unchecked_mut().0.take() }) else {
            unreachable!()
        };
        Poll::Ready(f(unsafe { get_state(cx) }))
    }
}

impl<S> StateAccessor<S> {
    pub fn with_state<R>(&mut self, f: impl FnOnce(&mut S) -> R) -> impl Future<Output = R> {
        StateAccessFuture(Some(f), PhantomData::<S>)
    }
}

pub fn to_handler<S>(async_callback: impl AsyncFnOnce(StateAccessor<S>)) -> impl Handler<S> {
    FutureHandler(Some(async_callback(StateAccessor(PhantomData))))
}
