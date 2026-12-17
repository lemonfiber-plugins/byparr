//! A resolver whose every name it could not answer is asked again, each ask it could not
//! answer told in the resolver's own words.

use std::net::IpAddr;
use std::time::Duration;

use async_trait::async_trait;
use lemonfiber_ports::resolve::Resolver;

/// How many times a name is asked before it is taken as unresolved.
pub const TRIES: u32 = 3;

/// How long apart two asks of one name are.
pub const APART: Duration = Duration::from_secs(1);

/// What is told of an ask the resolver could not answer.
pub type Telling = Box<dyn Fn(&str) + Send + Sync>;

/// The resolver it holds, a name it could not answer asked again up to [`TRIES`] times in
/// all, [`APART`] apart, each ask it could not answer told to `told`.
pub struct Again<R> {
    resolver: R,
    told: Telling,
}

impl<R> Again<R> {
    /// `resolver`, each name it could not answer asked again, each such ask told to `told`.
    #[must_use]
    pub fn new(resolver: R, told: Telling) -> Self {
        Self { resolver, told }
    }
}

#[async_trait]
impl<R: Resolver> Resolver for Again<R> {
    async fn addresses(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, String> {
        let mut asked = 1;
        loop {
            let started = tokio::time::Instant::now();
            let answered = self.resolver.addresses(host, port).await;
            if let Err(said) = &answered {
                (self.told)(&format!(
                    "a host was not resolved on ask {asked} of {TRIES}, after {} ms: {}",
                    started.elapsed().as_millis(),
                    said.replace(host, "the host")
                ));
            }
            match answered {
                Err(_) if asked < TRIES => {
                    asked += 1;
                    tokio::time::sleep(APART).await;
                }
                answered => return answered,
            }
        }
    }
}

#[cfg(test)]
mod tests;
