//! A lock that is handed on in the order in which it was asked for. The one in
//! `futures` lets later requests overtake, so that saving could come before
//! the last changes.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::poll_fn,
    task::{Poll, Waker},
};

#[derive(Default)]
pub struct Turns {
    next: Cell<u64>,
    queue: RefCell<VecDeque<(u64, Option<Waker>)>>,
}

/// A place in the queue, given up when dropped.
pub struct Turn<'a> {
    turns: &'a Turns,
    ticket: u64,
}

impl Turns {
    /// Wait until everybody who asked before is done.
    pub async fn take(&self) -> Turn<'_> {
        let ticket = self.next.get();
        self.next.set(ticket + 1);
        self.queue.borrow_mut().push_back((ticket, None));
        let turn = Turn { turns: self, ticket };
        poll_fn(|context| {
            let mut queue = self.queue.borrow_mut();
            if queue.front().is_some_and(|f| f.0 == ticket) {
                return Poll::Ready(());
            }
            if let Some(place) = queue.iter_mut().find(|p| p.0 == ticket) {
                place.1 = Some(context.waker().clone());
            }
            Poll::Pending
        })
        .await;
        turn
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let next = {
            let mut queue = self.turns.queue.borrow_mut();
            queue.retain(|p| p.0 != self.ticket);
            queue.front_mut().and_then(|f| f.1.take())
        };
        if let Some(waker) = next {
            waker.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::{executor::LocalPool, task::LocalSpawnExt};
    use std::rc::Rc;

    async fn yield_once() {
        let mut waited = false;
        poll_fn(|context| {
            context.waker().wake_by_ref();
            if std::mem::replace(&mut waited, true) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    #[test]
    fn nobody_overtakes() {
        let (turns, order) = (Rc::new(Turns::default()), Rc::new(RefCell::new(Vec::new())));
        let mut pool = LocalPool::new();
        for i in 0..20 {
            let (turns, order) = (turns.clone(), order.clone());
            pool.spawner()
                .spawn_local(async move {
                    // Some give up their place while they wait.
                    if i % 5 == 3 {
                        let _ = futures::poll!(Box::pin(turns.take()));
                        return;
                    }
                    let turn = turns.take().await;
                    yield_once().await;
                    order.borrow_mut().push(i);
                    drop(turn);
                    // Asking again at once goes to the end.
                    let _turn = turns.take().await;
                    order.borrow_mut().push(100 + i);
                })
                .unwrap();
        }
        pool.run();
        let first: Vec<_> = (0..20).filter(|i| i % 5 != 3).collect();
        let again: Vec<_> = first.iter().map(|i| i + 100).collect();
        assert_eq!(*order.borrow(), [first, again].concat());
    }
}
