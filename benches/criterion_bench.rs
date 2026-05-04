use criterion::{black_box, criterion_group, criterion_main, Criterion};
use std::pin::Pin;
use stateless_future::{run, to_handler, StateAccessor, Handler};

#[derive(Clone)]
struct GameState {
    counter: u32,
    value: u64,
}

async fn increment_handler(mut state: StateAccessor<GameState>) {
    state
        .with_state(|s| {
            s.counter += 1;
        })
        .await;
}

async fn aggregate_handler(mut state: StateAccessor<GameState>) {
    state
        .with_state(|s| {
            s.value += s.counter as u64;
        })
        .await;
}

fn benchmark_run(c: &mut Criterion) {
    c.bench_function("run_two_handlers", |b| {
        b.iter(|| {
            let mut state = GameState { counter: 0, value: 0 };
            let mut handlers: Vec<Pin<Box<dyn Handler<GameState>>>> = vec![
                Box::pin(to_handler(increment_handler)),
                Box::pin(to_handler(aggregate_handler)),
            ];
            run(black_box(&mut state), black_box(&mut handlers));
        })
    });
}

criterion_group!(benches, benchmark_run);
criterion_main!(benches);
