use std::{future::Future, pin::Pin, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::{api::BasicQuote, daemon::DaemonEvent, MooError};

pub(crate) trait FanoutState {
    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>>;
}

pub(crate) async fn route_quote<S>(state: &Arc<Mutex<S>>, quote: BasicQuote)
where
    S: FanoutState,
{
    let recipients = {
        let mut state = state.lock().await;
        state.route_basic_quote(quote.clone())
    };
    for tx in recipients {
        let _ = tx.send(DaemonEvent::BasicQuote(quote.clone())).await;
    }
}

pub(crate) async fn run_push_router<S, F>(mut recv_next: F, state: Arc<Mutex<S>>)
where
    S: FanoutState + Send + 'static,
    F: AsyncBasicQuoteStream + Send + 'static,
{
    loop {
        match recv_next.recv_basic_quote().await {
            Ok(quote) => route_quote(&state, quote).await,
            Err(err) => {
                tracing::warn!(error = %err, "daemon push router stopped");
                break;
            }
        }
    }
}

pub(crate) trait AsyncBasicQuoteStream {
    fn recv_basic_quote<'a>(
        &'a mut self,
    ) -> Pin<Box<dyn Future<Output = Result<BasicQuote, MooError>> + Send + 'a>>;
}

impl AsyncBasicQuoteStream for crate::BasicQuoteStream {
    fn recv_basic_quote<'a>(
        &'a mut self,
    ) -> Pin<Box<dyn Future<Output = Result<BasicQuote, MooError>> + Send + 'a>> {
        Box::pin(self.recv())
    }
}
