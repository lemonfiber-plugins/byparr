use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use async_trait::async_trait;
use lemonfiber_ports::resolve::Resolver;

use super::{Again, APART, TRIES};

const PUBLIC: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 215, 14));

const TAKING: Duration = Duration::from_millis(5_000);

/// A resolver that cannot answer its first `failing` asks and answers [`PUBLIC`] after,
/// each ask taking [`TAKING`].
struct Recovering {
    failing: u32,
    asked: AtomicU32,
}

impl Recovering {
    fn after(failing: u32) -> Self {
        Self {
            failing,
            asked: AtomicU32::new(0),
        }
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Resolver for Recovering {
    async fn addresses(&self, host: &str, _port: u16) -> Result<Vec<IpAddr>, String> {
        tokio::time::sleep(TAKING).await;
        if self.asked.fetch_add(1, Ordering::SeqCst) < self.failing {
            Err(format!("{host}: Temporary failure in name resolution"))
        } else {
            Ok(vec![PUBLIC])
        }
    }
}

/// `Recovering::after(failing)` asked again, and what it told.
fn again(failing: u32) -> (Again<Recovering>, Receiver<String>) {
    let (telling, told) = channel();
    let again = Again::new(
        Recovering::after(failing),
        Box::new(move |said: &str| {
            let _ = telling.send(said.to_owned());
        }),
    );
    (again, told)
}

fn unanswered(ask: u32) -> String {
    format!(
        "a host was not resolved on ask {ask} of {TRIES}, after 5000 ms: the host: Temporary \
         failure in name resolution"
    )
}

#[tokio::test(start_paused = true)]
async fn a_name_the_resolver_could_not_answer_is_asked_again_until_it_answers() {
    let (again, told) = again(TRIES - 1);
    let started = tokio::time::Instant::now();

    let answered = again.addresses("example.com", 443).await;

    assert_eq!(answered, Ok(vec![PUBLIC]));
    assert_eq!(again.resolver.asked(), TRIES);
    assert_eq!(started.elapsed(), APART * (TRIES - 1) + TAKING * TRIES);
    assert_eq!(
        told.try_iter().collect::<Vec<_>>(),
        vec![unanswered(1), unanswered(2)]
    );
}

#[tokio::test(start_paused = true)]
async fn a_name_answered_at_once_is_asked_once_and_tells_nothing() {
    let (again, told) = again(0);
    let started = tokio::time::Instant::now();

    assert_eq!(again.addresses("example.com", 443).await, Ok(vec![PUBLIC]));
    assert_eq!(again.resolver.asked(), 1);
    assert_eq!(started.elapsed(), TAKING);
    assert_eq!(told.try_iter().count(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_name_never_answered_is_unresolved_after_every_try_each_told_without_the_host() {
    let (again, told) = again(u32::MAX);

    let answered = again.addresses("example.com", 443).await;

    assert_eq!(
        answered,
        Err("example.com: Temporary failure in name resolution".to_owned())
    );
    assert_eq!(again.resolver.asked(), TRIES);
    assert_eq!(
        told.try_iter().collect::<Vec<_>>(),
        (1..=TRIES).map(unanswered).collect::<Vec<_>>()
    );
}
