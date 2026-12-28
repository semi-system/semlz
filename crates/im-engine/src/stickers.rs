use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use im_chat::{search_stickers, sticker_packs, sticker_words, stickers_for, stickers_of};
use im_model::{ErrorCode, StickerId, StickerPack};
use im_transport::HttpClient;

use crate::account::Account;

const RECENT: usize = 24;

/// Which stickers to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StickerChoice {
    /// Those that were sent last.
    Recent,
    Pack(u32),
    Words(String),
    /// Those that fit these words, which somebody is still writing. The service only hears of them if they are among
    /// those that it has told us, and never of anything else.
    Fitting(String),
}

/// What has been asked for since the application started. The lists rarely change.
#[derive(Default)]
pub(crate) struct Stickers(Mutex<Known>);

#[derive(Default)]
struct Known {
    packs: Option<Vec<StickerPack>>,
    contents: HashMap<u32, Vec<StickerId>>,
    words: Option<HashSet<String>>,
    fitting: HashMap<String, Vec<StickerId>>,
}

impl Stickers {
    pub(crate) async fn packs(
        &self,
        account: &Account,
        http: &HttpClient,
    ) -> Result<Vec<StickerPack>, ErrorCode> {
        if let Some(packs) = &self.known().packs {
            return Ok(packs.clone());
        }
        let packs = sticker_packs(http, &*account.session()?).await?;
        self.known().packs = Some(packs.clone());
        Ok(packs)
    }

    pub(crate) async fn choose(
        &self,
        account: &Account,
        http: &HttpClient,
        choice: StickerChoice,
    ) -> Result<Vec<StickerId>, ErrorCode> {
        match choice {
            StickerChoice::Recent => {
                let store = account.store().ok_or(ErrorCode::Unavailable)?;
                let recent = store.recent_stickers(RECENT).await;
                recent.map_err(|_| ErrorCode::Internal)
            }
            StickerChoice::Pack(id) => {
                if let Some(stickers) = self.known().contents.get(&id) {
                    return Ok(stickers.clone());
                }
                let stickers = stickers_of(http, &*account.session()?, id).await?;
                self.known().contents.insert(id, stickers.clone());
                Ok(stickers)
            }
            StickerChoice::Words(words) => {
                search_stickers(http, &*account.session()?, &words).await
            }
            StickerChoice::Fitting(words) => self.fitting(account, http, &words).await,
        }
    }

    async fn fitting(
        &self,
        account: &Account,
        http: &HttpClient,
        words: &str,
    ) -> Result<Vec<StickerId>, ErrorCode> {
        let words = words.trim().to_lowercase();
        let session = account.session()?;
        if self.known().words.is_none() {
            let list = sticker_words(http, &session).await?;
            self.known().words = Some(list.into_iter().collect());
        }
        {
            let known = self.known();
            if !known.words.iter().any(|list| list.contains(&words)) {
                return Ok(Vec::new());
            }
            if let Some(stickers) = known.fitting.get(&words) {
                return Ok(stickers.clone());
            }
        }
        let stickers = stickers_for(http, &session, &words).await?;
        self.known().fitting.insert(words, stickers.clone());
        Ok(stickers)
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
