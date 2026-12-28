//! Brings in what was written before Semlz, from the phone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use im_chat::realtime::Outbox;
use im_chat::{Archives, Patience, Phone, PhoneNews, TransferStep, end_archive};
use im_model::{ConversationKind, ErrorCode};
use im_store::IncomingMessage;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_util::sync::CancellationToken;

use crate::account::Account;
use crate::{Change, RequestId};

/// How others see this computer.
pub(crate) const NAME: &str = "Semlz";
/// The key for phones with Android, in the store.
const ARCHIVE_KEY: &str = "archive key";

/// The transfer of one account, if there is one.
#[derive(Default)]
pub(crate) struct History {
    pub(crate) outbox: Outbox,
    running: Mutex<Option<Running>>,
}

struct Running {
    news: UnboundedSender<PhoneNews>,
    cancel: CancellationToken,
    /// `None` for a backup, which goes the other way.
    step: Option<TransferStep>,
}

/// Ends when it is dropped.
pub(crate) struct Listening<'a>(&'a History);

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        *self.0.running() = None;
    }
}

impl History {
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn hear(&self, news: PhoneNews) {
        if let Some(running) = &*self.running() {
            let _ = running.news.send(news);
        }
    }

    /// `None` if nothing is being brought in.
    pub(crate) fn step(&self) -> Option<TransferStep> {
        self.running().as_ref()?.step
    }

    /// Hears what the service says about a backup, for as long as the first of both is held. Only one thing can go
    /// on with the phone.
    pub(crate) fn listen(
        &self,
    ) -> Result<(Listening<'_>, UnboundedReceiver<PhoneNews>), ErrorCode> {
        let (news, heard) = unbounded_channel();
        let mut running = self.running();
        if running.is_some() {
            return Err(ErrorCode::Rejected);
        }
        *running = Some(Running {
            news,
            cancel: CancellationToken::new(),
            step: None,
        });
        Ok((Listening(self), heard))
    }

    pub(crate) fn cancel(&self) {
        if let Some(running) = &*self.running() {
            running.cancel.cancel();
        }
    }
}

impl Account {
    /// Someone has to agree on the phone. Whatever has arrived stays, also after a failure. Tells how
    /// many messages there were.
    pub(crate) async fn bring_history(
        self: &Arc<Self>,
        request: RequestId,
        from_ms: i64,
        patience: Patience,
    ) -> Result<u64, ErrorCode> {
        let session = self.session()?;
        let (sender, news) = unbounded_channel();
        let cancel = CancellationToken::new();
        {
            let mut running = self.history.running();
            if running.is_some() {
                return Err(ErrorCode::Rejected);
            }
            *running = Some(Running {
                news: sender,
                cancel: cancel.clone(),
                step: Some(TransferStep::default()),
            });
        }
        let store = self.store();
        let key = match &store {
            Some(store) => store.kept(ARCHIVE_KEY).await.ok().flatten(),
            None => None,
        };
        let archives = Archives::new(key.clone());
        let (new_key, mut new_keys) = unbounded_channel();
        let phone = Phone {
            http: &self.http,
            session: &session,
            outbox: &self.history.outbox,
            news,
            patience,
            archives: &archives,
            new_key,
        };
        let tell = |step| {
            if let Some(running) = &mut *self.history.running() {
                running.step = Some(step);
            }
            self.changes().mark(Change::Progress(request));
        };
        let (keep, mut arrived) = unbounded_channel();
        let work = cancel.run_until_cancelled(phone.hand_over(from_ms, NAME, tell, keep));
        let taking = async {
            let mut names = Names::default();
            let mut count = 0;
            while let Some(mut messages) = arrived.recv().await {
                names.fill_in(self, &mut messages).await;
                count += messages.len() as u64;
                self.keep_old(messages).await?;
            }
            Ok(count)
        };
        let keeping = async {
            while let Some(made) = new_keys.recv().await {
                if let Some(store) = store.as_ref().filter(|_| key.as_ref() != Some(&made)) {
                    let _ = store.keep(ARCHIVE_KEY, &made).await;
                }
            }
        };
        let (result, stored, ()) = tokio::join!(work, taking, keeping);
        let failed = !matches!(result, Some(Ok(())));
        end_archive(&self.http, &session, &archives, NAME, failed).await;
        *self.history.running() = None;
        self.changes().mark(Change::Progress(request));
        // Whoever stops it does not want to hear of a failure.
        result.unwrap_or(Ok(())).and(stored)
    }
}

/// The phone only names people by their ids.
#[derive(Default)]
struct Names {
    known: HashMap<String, String>,
    /// Groups whose members have been asked for.
    groups: Vec<String>,
}

impl Names {
    async fn fill_in(&mut self, account: &Account, messages: &mut [IncomingMessage]) {
        if self.known.is_empty() {
            let contacts = account.contacts();
            let people = contacts.iter();
            let people = people.filter(|one| one.id.kind == ConversationKind::Direct);
            let people = people.map(|one| (one.id.remote_id.clone(), one.name.clone()));
            self.known.extend(people);
        }
        for message in &mut *messages {
            if message.outgoing || !message.sender_name.is_empty() {
                continue;
            }
            let group = &message.conversation.remote_id;
            if message.conversation.kind == ConversationKind::Group
                && !self.known.contains_key(&message.sender_id)
                && !self.groups.contains(group)
            {
                self.groups.push(group.clone());
                let members = account.members(group).await.unwrap_or_default();
                let members = members.into_iter().map(|one| (one.id.remote_id, one.name));
                for (id, name) in members {
                    self.known.entry(id).or_insert(name);
                }
            }
            if let Some(name) = self.known.get(&message.sender_id) {
                message.sender_name.clone_from(name);
            }
        }
        // Strangers and companies are in no list.
        let nameless =
            |message: &&mut IncomingMessage| !message.outgoing && message.sender_name.is_empty();
        let mut unknown: Vec<_> = messages
            .iter_mut()
            .filter(nameless)
            .map(|message| message.sender_id.clone())
            .filter(|id| !self.known.contains_key(id))
            .collect();
        unknown.sort_unstable();
        unknown.dedup();
        let found = account.names_of(&unknown).await;
        self.known.extend(found);
        for id in unknown {
            self.known.entry(id).or_default(); // Asked once is enough.
        }
        for message in messages.iter_mut().filter(nameless) {
            if let Some(name) = self.known.get(&message.sender_id) {
                message.sender_name.clone_from(name);
            }
        }
    }
}
