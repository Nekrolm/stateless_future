use std::{
    cell::RefCell,
    marker::PhantomData,
    pin::Pin,
    task::{Context, Poll, RawWakerVTable, Waker},
};

type Status = Poll<()>;

// If finished -> should allways return Status::Ready;
pub trait Handler<S> {
    fn poll(self: Pin<&mut Self>, state: &mut S) -> Status;
}

pub fn run<S>(state: &mut S, handlers: &mut [Pin<Box<dyn Handler<S>>>]) {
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

// async fn go_to_hero<State>(_: &mut State) { }

// async fn draw_sheeps<State>(_: &mut State) { }

// async fn boss_behaviour<State>(world: &RefCell<State>) {
//     let mut world = world.borrow_mut();
//     go_to_hero(&mut world).await;
// }

// async fn background_animation<State>(world: &RefCell<State>) {
//     let mut world = world.borrow_mut();
//     draw_sheeps(&mut world).await;
// }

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

impl<S> StateAccessor<S> {
    pub async fn with_state<R>(&mut self, f: impl FnOnce(&mut S) -> R) -> R {
        let mut f = Some(f);
        std::future::poll_fn(move |ctx| {
            let Some(f) = f.take() else {
                unreachable!()
            };
            Poll::Ready(f( unsafe {
                get_state(ctx)
            }  ))
        }).await
    }
}


pub fn to_handler<S>(async_callback: impl AsyncFnOnce(StateAccessor<S>)) -> impl Handler<S> {
    FutureHandler(Some(async_callback(StateAccessor(PhantomData))))
}
