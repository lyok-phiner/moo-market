use std::{future::Future, pin::Pin, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::{
    api::{BasicQuote, OrderBookSnapshot},
    daemon::DaemonEvent,
    opend::{decode_order_book_push, QOT_UPDATE_ORDER_BOOK_PROTO_ID},
    transport::codec::OpendPacket,
    MooError,
};

pub(crate) trait FanoutState {
    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>>;
    fn route_order_book(&mut self, snapshot: OrderBookSnapshot);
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

pub(crate) async fn run_order_book_push_listener(
    mut packet_rx: tokio::sync::broadcast::Receiver<OpendPacket>,
    state: Arc<Mutex<impl FanoutState + Send + 'static>>,
) {
    loop {
        let packet = match packet_rx.recv().await {
            Ok(pkt) => pkt,
            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                tracing::debug!("OrderBook push listener stopped: broadcast closed");
                return;
            }
            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                tracing::warn!(count = n, "OrderBook push listener lagged");
                continue;
            }
        };
        if packet.proto_id != QOT_UPDATE_ORDER_BOOK_PROTO_ID {
            continue;
        }
        match decode_order_book_push(&packet) {
            Ok(snapshot) => {
                let mut state = state.lock().await;
                state.route_order_book(snapshot);
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to decode OrderBook push");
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
