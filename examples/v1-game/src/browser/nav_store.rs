//! The navigation selection's cooked nav tile store, fetched from a dev
//! server beside the valley's (NAVIGATION WP3.8).
//!
//! The store is fetched as the valley's is: [`DevClient`] reads the head and
//! manifest and fetches every product, each checked against its content
//! address. A nav tile store holds one small product per tile, tens of
//! thousands for the valley, and `DevClient` issues every request before it
//! awaits any; Chrome refuses that many requests in flight ("Failed to
//! fetch"). So the transport here holds at most [`IN_FLIGHT`] requests open
//! and starts the rest as those finish.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use thrum_asset::{AssetError, BrowserFetch, DevClient, Fetch, FetchReply};
use thrum_asset_gpu::RemoteFeed;
use wasm_bindgen::prelude::*;

use super::js_error;

/// Requests held open at once.
const IN_FLIGHT: usize = 64;

#[derive(Default)]
struct Slots {
    open: Cell<usize>,
    waiting: RefCell<VecDeque<Waker>>,
}

/// Waits for a free slot and takes it.
struct Take(Rc<Slots>);

impl Future for Take {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0.open.get() < IN_FLIGHT {
            self.0.open.set(self.0.open.get() + 1);
            Poll::Ready(())
        } else {
            self.0.waiting.borrow_mut().push_back(cx.waker().clone());
            Poll::Pending
        }
    }
}

fn give_back(slots: &Slots) {
    slots.open.set(slots.open.get() - 1);
    if let Some(waker) = slots.waiting.borrow_mut().pop_front() {
        waker.wake();
    }
}

#[derive(Default)]
struct Reply {
    value: Option<Result<FetchReply, AssetError>>,
    waker: Option<Waker>,
}

/// Waits for a request started on its own task.
struct Answer(Rc<RefCell<Reply>>);

impl Future for Answer {
    type Output = Result<FetchReply, AssetError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut reply = self.0.borrow_mut();
        if let Some(value) = reply.value.take() {
            Poll::Ready(value)
        } else {
            reply.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

/// [`BrowserFetch`] with at most [`IN_FLIGHT`] requests open. Each request
/// is queued when asked for, as `Fetch` wants, and starts once a slot frees.
#[derive(Clone, Default)]
struct HeldFetch {
    slots: Rc<Slots>,
}

impl Fetch for HeldFetch {
    fn get(&self, url: &str) -> impl Future<Output = Result<FetchReply, AssetError>> + use<> {
        let reply = Rc::new(RefCell::new(Reply::default()));
        let slots = Rc::clone(&self.slots);
        let url = url.to_owned();
        let filled = Rc::clone(&reply);
        wasm_bindgen_futures::spawn_local(async move {
            Take(Rc::clone(&slots)).await;
            let value = BrowserFetch.get(&url).await;
            give_back(&slots);
            let waker = {
                let mut reply = filled.borrow_mut();
                reply.value = Some(value);
                reply.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        });
        Answer(reply)
    }
}

/// A fetched nav tile store, for [`super::BrowserGame::set_navigation_store`].
#[wasm_bindgen]
pub struct CookedNavStore {
    pub(super) feed: RemoteFeed,
}

/// Fetch the current publication of a nav tile store from a dev server
/// origin such as `http://127.0.0.1:7878`. Every product is verified against
/// its content address.
///
/// # Errors
/// Returns a malformed origin, a transport failure, an empty store or a product mismatch.
#[wasm_bindgen]
pub async fn fetch_cooked_nav_store(origin: String) -> Result<CookedNavStore, JsValue> {
    let mut client = DevClient::new(HeldFetch::default(), &origin).map_err(js_error)?;
    let generation = client
        .poll()
        .await
        .map_err(js_error)?
        .ok_or_else(|| JsValue::from_str("the nav tile store has no publication yet"))?;
    Ok(CookedNavStore {
        feed: RemoteFeed::new(generation),
    })
}
