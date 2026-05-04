use criterion::{Criterion, criterion_group, criterion_main};
use stateless_future::{Handler, StateAccessor, run, suspend, to_handler};
use std::cell::RefCell;
use std::pin::{Pin, pin};
use std::task::Context;
use std::{hint::black_box, task::Waker};

#[derive(Clone, Debug)]
struct GameState {
    counter: u32,
    value: u64,
}

async fn increment_handler(mut state: StateAccessor<GameState>) {
    for _ in 0..100 {
        state
            .with_state(|s| {
                s.counter += 1;
            })
            .await;
        suspend().await;
    }
}

async fn aggregate_handler(mut state: StateAccessor<GameState>) {
    for _ in 0..100 {
        state
            .with_state(|s| {
                s.value += s.counter as u64;
            })
            .await;
        suspend().await;
    }
}

fn benchmark_run(c: &mut Criterion) {
    c.bench_function("run_two_handlers", |b| {
        b.iter(|| {
            let mut state = GameState {
                counter: 0,
                value: 0,
            };
            let increment_handler1: Pin<&mut dyn Handler<GameState>> =
                pin!(to_handler(increment_handler));
            let aggregate_handler1: Pin<&mut dyn Handler<GameState>> =
                pin!(to_handler(aggregate_handler));
            let increment_handler2: Pin<&mut dyn Handler<GameState>> =
                pin!(to_handler(increment_handler));
            let aggregate_handler2: Pin<&mut dyn Handler<GameState>> =
                pin!(to_handler(aggregate_handler));

            let handlers = &mut [
                increment_handler1,
                aggregate_handler1,
                increment_handler2,
                aggregate_handler2,
            ];
            run(black_box(&mut state), black_box(handlers));
        })
    });

    c.bench_function("run_two_rc_handlers", |b| {
        b.iter(|| {
            let state = RefCell::new(GameState {
                counter: 0,
                value: 0,
            });
            run_refcell_example(state);
        });
    });
}

async fn increment_handler_rc(state: &RefCell<GameState>) {
    for _ in 0..100 {
        state.borrow_mut().counter += 1;
        suspend().await;
    }
}

async fn aggregate_handler_rc(state: &RefCell<GameState>) {
    for _ in 0..100 {
        {
            let mut s = state.borrow_mut();
            s.value += s.counter as u64;
        }
        suspend().await;
    }
}

fn run_refcell_example(state: RefCell<GameState>) {
    let routine = async {
        let increment_handler1: Pin<&mut dyn Future<Output = ()>> =
            pin!(increment_handler_rc(black_box(&state)));
        let aggregate_handler1: Pin<&mut dyn Future<Output = ()>> =
            pin!(aggregate_handler_rc(black_box(&state)));
        let increment_handler2: Pin<&mut dyn Future<Output = ()>> =
            pin!(increment_handler_rc(black_box(&state)));
        let aggregate_handler2: Pin<&mut dyn Future<Output = ()>> =
            pin!(aggregate_handler_rc(black_box(&state)));

        futures::join!(
            increment_handler1,
            aggregate_handler1,
            increment_handler2,
            aggregate_handler2,
        );
    };
    run_future(routine);
}

fn run_future(f: impl Future<Output = ()>) {
    let waker = Waker::noop();
    let mut ctx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if f.as_mut().poll(&mut ctx).is_ready() {
            break;
        }
    }
}

criterion_group!(benches, benchmark_run);
criterion_main!(benches);
