//! The course of a call, from the first ring to the end. There is one at a time, for all accounts together.

use std::collections::{HashSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use im_call::feedback::Arrivals;
use im_call::order::{Next, Order as Queue};
use im_call::relay::{self, FromRelay, Parties};
use im_call::{picture, rtcp, rtp};
use im_chat::{CallNews, CallResult, Invitation, Meeting, Reach, Relay};
use im_codec::{
    CodedPicture, FilmPicture, Found, OpenH264, Output, SPEECH_FRAME, Speech, SpeechDecoder,
    SpeechEncoder, Talk, View, has_microphone,
};
use im_model::{AccountId, ErrorCode};
use im_transport::{AuthorizedSession, HttpClient};
use im_update::OpenH264File;
use tokio::net::UdpSocket;
use tokio::runtime::Handle;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::{Interval, MissedTickBehavior, interval, sleep, sleep_until, timeout};

use crate::account::Account;
use crate::bell::{Bell, Ring};
use crate::sight::{Sight, Window};
use crate::studio::{NotShown, Studio, nothing};
use crate::tape::{Ours, Recorder, Taping};
use crate::{Change, ChangeSet};

/// Longer than the service lets it ring anywhere.
const RINGS_FOR: Duration = Duration::from_secs(60);
/// How long relays may take to answer. The best one of those that did within the first part is taken.
const FIRST_ANSWERS: Duration = Duration::from_millis(300);
const LAST_ANSWER: Duration = Duration::from_secs(4);
const PING_EVERY: Duration = Duration::from_millis(400);
const REPORT_EVERY: Duration = Duration::from_secs(2);
const FRAME: Duration = Duration::from_millis(20);
/// Without anything from the other side for this long, it is over.
const SILENT_FOR: Duration = Duration::from_secs(20);
/// Without anything for this long, the connection is said to be weak.
const WEAK_AFTER: Duration = Duration::from_secs(3);
/// Of 256. One in ten is what can be heard.
const WEAK_LOSS: u8 = 26;
const ECHOES: u32 = 7;
/// Everything else that happens at the start comes first.
const PREPARES_AFTER: Duration = Duration::from_secs(8);
const ACKNOWLEDGE_EVERY: Duration = Duration::from_millis(200);
/// How many packets can be asked for again: two seconds of them.
const KEPT: usize = 100;
/// About a second of pictures.
const PICTURES_KEPT: usize = 256;
/// Seconds before the report of a call is sent again, if there is no connection.
const REPORT_AGAIN: [u64; 7] = [1, 1, 2, 3, 5, 8, 13];
/// How often a device that is missing is looked for.
const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallStep {
    /// We are calling, and nothing rings yet.
    Calling,
    /// It rings here or there.
    Ringing,
    /// Picked up, but nothing is heard yet.
    Connecting,
    Talking,
    Over(CallEnd),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallEnd {
    /// By either side, after it had begun.
    HungUp,
    /// Whoever called has given up.
    GivenUp,
    /// Whoever was called did not want to, or was talking to somebody else.
    Declined,
    NoAnswer,
    /// Another device of ours has taken care of it.
    Elsewhere,
    /// The service does not allow it, or cannot do it.
    Refused,
    /// The connection is gone, or there never was one.
    Lost,
    /// There is no microphone or no loudspeaker, or we may not use it.
    NoDevice,
}

/// Whether the other side can see us.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Showing {
    #[default]
    Off,
    /// The camera opens, or OpenH264 is being fetched.
    Preparing,
    On,
    Failed(NotShown),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallState {
    pub account: AccountId,
    pub person: String,
    pub incoming: bool,
    /// Whoever calls wants to be seen as well.
    pub is_video: bool,
    /// The size of the picture of the other side, if there is one.
    pub sight: Option<(u32, u32)>,
    pub step: CallStep,
    /// How long they have been talking, also after the end.
    pub talked: Duration,
    pub muted: bool,
    /// Nobody hears or sees anybody until we go on.
    pub held: bool,
    /// The other side cannot hear us because there is no microphone. One that comes is used at once.
    pub deaf: bool,
    /// The other side has turned its microphone off.
    pub silent_there: bool,
    pub weak: bool,
    pub showing: Showing,
    /// It is a screen that is shown or prepared, and not we ourselves.
    pub shows_screen: bool,
    /// The size of our own picture, if there is one.
    pub own_sight: Option<(u32, u32)>,
    /// What is kept of it.
    pub taping: Taping,
    /// How loud it is here, from 0 to 255.
    pub level: u8,
}

enum Order {
    News(CallNews),
    Accept,
    HangUp,
    Mute(bool),
    Hold(bool),
    Show(Option<View>),
    /// Keeps the call in this file, whose name still needs an ending, or ends that.
    Tape(Option<PathBuf>),
}

struct Active {
    state: CallState,
    since: Option<Instant>,
    /// Closed once it is over.
    orders: UnboundedSender<Order>,
    call: Option<u32>,
}

pub(crate) struct Calls {
    changes: Arc<ChangeSet>,
    sound: Output,
    /// The accounts that nobody wants to be called with here.
    quiet: Mutex<HashSet<AccountId>>,
    /// For tests: everything for a relay goes there.
    through: Option<SocketAddr>,
    active: Mutex<Option<Active>>,
    /// Where the pictures of this call are shown.
    window: Mutex<Window>,
    /// Our own picture, while there is one.
    own_window: Arc<Mutex<Option<Window>>>,
    taping: Arc<Mutex<Taping>>,
    openh264: CoderSource,
    bell: Bell,
    runtime: Handle,
}

impl Calls {
    pub(crate) fn new(
        changes: Arc<ChangeSet>,
        sound: Output,
        through: Option<SocketAddr>,
        openh264: CoderSource,
        runtime: Handle,
    ) -> Self {
        Self {
            changes,
            sound,
            quiet: Mutex::default(),
            through,
            active: Mutex::default(),
            window: Mutex::default(),
            own_window: Arc::default(),
            taping: Arc::default(),
            openh264,
            bell: Bell::new(sound),
            runtime,
        }
    }

    /// The one going on, or how the last one has ended.
    pub(crate) fn state(&self) -> Option<CallState> {
        let active = self.lock();
        let active = active.as_ref()?;
        let mut state = active.state.clone();
        if let (Some(since), CallStep::Talking) = (active.since, state.step) {
            state.talked = since.elapsed();
        }
        state.taping = lock(&self.taping).clone();
        Some(state)
    }

    pub(crate) fn take_picture(&self) -> Option<FilmPicture> {
        self.window().take()
    }

    pub(crate) fn take_own_picture(&self) -> Option<FilmPicture> {
        lock(&self.own_window).as_ref()?.take()
    }

    fn window(&self) -> Window {
        lock(&self.window).clone()
    }

    /// A new one for each call, so that nothing of the last can still come.
    fn open_window(&self) -> Window {
        let window = Window::default();
        *lock(&self.window) = window.clone();
        window
    }

    /// Forgets the last one.
    pub(crate) fn dismiss(self: &Arc<Self>) {
        let mut active = self.lock();
        if active.as_ref().is_some_and(Active::is_over) {
            *active = None;
            drop(active);
            self.ring();
            self.changes.mark(Change::Call);
        }
    }

    pub(crate) fn accept(&self) -> Result<(), ErrorCode> {
        self.order(Order::Accept)
    }

    /// Also gives up or declines.
    pub(crate) fn hang_up(&self) -> Result<(), ErrorCode> {
        self.order(Order::HangUp)
    }

    pub(crate) fn take(&self, account: &AccountId, are_taken: bool) {
        let mut quiet = self.quiet.lock().unwrap_or_else(PoisonError::into_inner);
        if are_taken {
            quiet.remove(account);
        } else {
            quiet.insert(*account);
        }
    }

    pub(crate) fn show(&self, view: Option<View>) -> Result<(), ErrorCode> {
        self.order(Order::Show(view))
    }

    pub(crate) fn tape(&self, base: Option<PathBuf>) -> Result<(), ErrorCode> {
        self.order(Order::Tape(base))
    }

    pub(crate) fn openh264(&self) -> &CoderSource {
        &self.openh264
    }

    pub(crate) fn mute(&self, muted: bool) -> Result<(), ErrorCode> {
        self.order(Order::Mute(muted))
    }

    pub(crate) fn hold(&self, held: bool) -> Result<(), ErrorCode> {
        self.order(Order::Hold(held))
    }

    fn order(&self, order: Order) -> Result<(), ErrorCode> {
        let active = self.lock();
        let sent = active
            .as_ref()
            .map(|active| active.orders.send(order).is_ok());
        sent.filter(|sent| *sent)
            .map(|_| ())
            .ok_or(ErrorCode::NotFound)
    }

    /// Ends a call of this account, or of any, and waits a moment until the other side knows.
    pub(crate) async fn end_for(&self, account: Option<AccountId>) {
        let orders = {
            let active = self.lock();
            let active = active.as_ref().filter(|active| {
                !active.is_over() && account.is_none_or(|account| account == active.state.account)
            });
            let Some(active) = active else { return };
            let _ = active.orders.send(Order::HangUp);
            active.orders.clone()
        };
        let _ = timeout(Duration::from_secs(3), orders.closed()).await;
    }

    pub(crate) fn start(
        self: &Arc<Self>,
        account: &Arc<Account>,
        person: &str,
        shows: bool,
    ) -> Result<(), ErrorCode> {
        let session = account.session()?;
        let orders = self
            .begin(account.id, person, false, shows, None)
            .ok_or(ErrorCode::Rejected)?;
        let mut course = Course::new(self, account, session, person, orders);
        course.shows = shows.then_some(View::Camera);
        tokio::spawn(course.run(None));
        Ok(())
    }

    /// Something has come over the socket of an account.
    pub(crate) fn hear(self: &Arc<Self>, account: &Arc<Account>, news: CallNews) {
        let CallNews::Invited(invitation) = news else {
            let active = self.lock();
            let mine = active
                .as_ref()
                .filter(|active| active.state.account == account.id);
            if let Some(active) = mine.filter(|active| active.call == Some(call_of(&news))) {
                let _ = active.orders.send(Order::News(news));
            }
            return;
        };
        let quiet = self
            .quiet
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&account.id);
        if quiet {
            return; // Not even a no, or the phone would stop ringing.
        }
        let Ok(session) = account.session() else {
            return;
        };
        let call = invitation.meeting.call;
        if self
            .lock()
            .as_ref()
            .is_some_and(|active| active.call == Some(call))
        {
            return; // It comes more than once.
        }
        let is_video = invitation.is_video;
        let begun = self.begin(account.id, &invitation.caller, true, is_video, Some(call));
        let Some(orders) = begun else {
            // We are talking to somebody else.
            let http = account.http.clone();
            tokio::spawn(
                async move { im_chat::decline_call(&http, &session, &invitation, true).await },
            );
            return;
        };
        let course = Course::new(self, account, session, &invitation.caller, orders);
        tokio::spawn(course.run(Some(invitation)));
    }

    /// `None` if there is one already.
    fn begin(
        self: &Arc<Self>,
        account: AccountId,
        person: &str,
        incoming: bool,
        is_video: bool,
        call: Option<u32>,
    ) -> Option<UnboundedReceiver<Order>> {
        let (orders, taken) = unbounded_channel();
        let mut active = self.lock();
        if active.as_ref().is_some_and(|active| !active.is_over()) {
            return None;
        }
        *active = Some(Active {
            state: CallState {
                account,
                person: person.into(),
                incoming,
                is_video,
                sight: None,
                step: if incoming {
                    CallStep::Ringing
                } else {
                    CallStep::Calling
                },
                talked: Duration::ZERO,
                muted: false,
                held: false,
                deaf: false,
                silent_there: false,
                weak: false,
                showing: Showing::Off,
                shows_screen: false,
                own_sight: None,
                taping: Taping::default(),
                level: 0,
            },
            since: None,
            orders,
            call,
        });
        drop(active);
        *lock(&self.taping) = Taping::default();
        self.ring();
        self.changes.mark(Change::Call);
        // Better to learn of it while it rings than when somebody asks whether we are there.
        let calls = self.clone();
        self.runtime.spawn_blocking(move || {
            if !has_microphone(calls.sound) {
                calls.change(|active| active.state.deaf = true);
            }
        });
        Some(taken)
    }

    /// Tells the interface if anything but the level is different.
    fn change(self: &Arc<Self>, change: impl FnOnce(&mut Active)) {
        let quiet = |state: &CallState| CallState {
            level: 0,
            ..state.clone()
        };
        let (before, after) = {
            let mut active = self.lock();
            let Some(active) = active.as_mut() else {
                return;
            };
            let before = quiet(&active.state);
            change(active);
            (before, quiet(&active.state))
        };
        if before.step != after.step {
            self.ring();
        }
        if before != after {
            self.changes.mark(Change::Call);
        }
    }

    /// Lets one hear what is going on. Opening the loudspeaker may take a moment, and nobody waits for it.
    fn ring(self: &Arc<Self>) {
        let calls = self.clone();
        // Several of these may overtake each other, so each looks for itself how things are.
        self.runtime
            .spawn_blocking(move || calls.bell.ring(|| calls.wanted_ring()));
    }

    fn wanted_ring(&self) -> Option<Ring> {
        let active = self.lock();
        let state = &active.as_ref()?.state;
        match state.step {
            CallStep::Ringing if state.incoming => Some(Ring::Here),
            CallStep::Ringing => Some(Ring::There),
            CallStep::Over(CallEnd::Declined | CallEnd::NoAnswer | CallEnd::Refused)
                if !state.incoming =>
            {
                Some(Ring::Busy)
            }
            _ => None,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Active>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Active {
    fn is_over(&self) -> bool {
        matches!(self.state.step, CallStep::Over(_))
    }
}

fn call_of(news: &CallNews) -> u32 {
    match news {
        CallNews::Invited(invitation) => invitation.meeting.call,
        CallNews::Rings(call)
        | CallNews::Refused { call, .. }
        | CallNews::Over(call)
        | CallNews::WantsPictures(call) => *call,
        CallNews::Accepted { call, .. }
        | CallNews::Microphone { call, .. }
        | CallNews::Camera { call, .. } => *call,
    }
}

/// Everything about one call that nobody else needs to know.
struct Course {
    calls: Weak<Calls>,
    through: Option<SocketAddr>,
    sound: Output,
    http: HttpClient,
    session: Arc<AuthorizedSession>,
    person: String,
    orders: UnboundedReceiver<Order>,
    /// What is shown, or was wished for before anybody has picked up.
    shows: Option<View>,
    /// The other side believes that it sees a screen.
    told_of_screen: bool,
    /// The other side was in another call.
    busy_there: bool,
}

impl Course {
    fn new(
        calls: &Arc<Calls>,
        account: &Account,
        session: Arc<AuthorizedSession>,
        person: &str,
        orders: UnboundedReceiver<Order>,
    ) -> Self {
        Self {
            calls: Arc::downgrade(calls),
            through: calls.through,
            sound: calls.sound,
            http: account.http.clone(),
            session,
            person: person.into(),
            orders,
            shows: None,
            told_of_screen: false,
            busy_there: false,
        }
    }

    async fn run(mut self, invitation: Option<Box<Invitation>>) {
        let end = match &invitation {
            None => self.call().await,
            Some(invitation) => self.be_called(invitation).await,
        };
        log::info!("a call has ended: {end:?}");
        let mut report = None;
        self.change(|active| {
            if let Some(since) = active.since {
                active.state.talked = since.elapsed();
            }
            report = active.call.zip(self.result(active, end));
            active.state.sight = None;
            active.state.step = CallStep::Over(end);
        });
        if let Some((call, result)) = report {
            let by_us = invitation.is_none();
            let (http, session) = (&self.http, &self.session);
            let mut waits = REPORT_AGAIN.iter();
            loop {
                let told =
                    im_chat::report_call(http, session, &self.person, call, by_us, result).await;
                match (told, waits.next()) {
                    (Err(ErrorCode::Network | ErrorCode::Timeout), Some(seconds)) => {
                        sleep(Duration::from_secs(*seconds)).await;
                    }
                    (Err(error), _) => {
                        log::info!("the service did not take the report of a call: {error:?}");
                        break;
                    }
                    (Ok(()), _) => break,
                }
            }
        }
    }

    /// What the service is told of it. `None` if there was nothing to speak of, or another device does it.
    fn result(&self, active: &Active, end: CallEnd) -> Option<CallResult> {
        if active.since.is_some() {
            let seconds = active.state.talked.as_secs();
            return Some(CallResult::Talked(
                u32::try_from(seconds).unwrap_or(u32::MAX),
            ));
        }
        let has_rung = active.state.step != CallStep::Calling;
        Some(match (active.state.incoming, end) {
            (_, CallEnd::Elsewhere | CallEnd::Refused) => return None,
            (false, CallEnd::Lost | CallEnd::NoDevice) if !has_rung => return None,
            (false, CallEnd::Declined) if self.busy_there => CallResult::Busy,
            (false, CallEnd::Declined) => CallResult::Declined,
            (false, _) if has_rung => CallResult::Unanswered,
            (false, _) => CallResult::Unreached,
            (true, CallEnd::Declined) => CallResult::DeclinedHere,
            (true, CallEnd::GivenUp) => CallResult::GivenUp,
            (true, CallEnd::NoAnswer) => CallResult::Missed,
            (true, _) => CallResult::Failed,
        })
    }

    fn change(&self, change: impl FnOnce(&mut Active)) {
        if let Some(calls) = self.calls.upgrade() {
            calls.change(change);
        }
    }

    fn step(&self, step: CallStep) {
        self.change(|active| active.state.step = step);
    }

    async fn call(&mut self) -> CallEnd {
        let Ok(speech) = load_speech().await else {
            return CallEnd::NoDevice;
        };
        let asked = im_chat::ask_for_call(
            &self.http,
            &self.session,
            &self.person,
            new_number(),
            self.shows.is_some(),
        )
        .await;
        let meeting = match asked {
            Ok(meeting) => meeting,
            Err(ErrorCode::Rejected) => return CallEnd::Refused,
            Err(_) => return CallEnd::Lost,
        };
        let call = meeting.call;
        self.change(|active| active.call = Some(call));
        let Some(mut way) = Way::reach(&meeting, true, self.through).await else {
            return CallEnd::Lost;
        };
        // Nothing rings yet, so there is nobody to tell.
        if self.has_hung_up() {
            return CallEnd::GivenUp;
        }
        let rings = im_chat::invite(
            &self.http,
            &self.session,
            &self.person,
            &meeting,
            way.relay,
            &way.reached,
            self.shows.is_some(),
        );
        match rings.await {
            Ok(()) => {}
            Err(ErrorCode::Rejected) => return CallEnd::Refused,
            Err(_) => return CallEnd::Lost,
        }
        let deadline = tokio::time::Instant::now() + RINGS_FOR;
        let mut pings = every(PING_EVERY);
        let end = loop {
            tokio::select! {
                order = self.orders.recv() => match order {
                    None | Some(Order::HangUp) => break CallEnd::GivenUp,
                    Some(Order::Mute(muted)) => self.change(|active| active.state.muted = muted),
                    Some(Order::Show(shows)) => self.wish(shows),
                    Some(Order::News(CallNews::Rings(_))) => {
                        log::info!("call: it rings");
                        self.step(CallStep::Ringing);
                    }
                    Some(Order::News(CallNews::Accepted { relay, .. })) => {
                        way.choose(relay);
                        // Nothing is lost if this is: they notice when they hear us.
                        let _ = im_chat::confirm_call(&self.http, &self.session, &self.person, call).await;
                        let is_video = self.shows.is_some();
                        return self.talk(speech, way, call, is_video).await;
                    }
                    Some(Order::News(CallNews::Refused { busy, .. })) => {
                        self.busy_there = busy;
                        return CallEnd::Declined;
                    }
                    Some(Order::News(CallNews::Over(_))) => return CallEnd::Declined,
                    Some(_) => {}
                },
                () = sleep_until(deadline) => break CallEnd::NoAnswer,
                _ = pings.tick() => way.keep_open().await,
            }
        };
        let _ = im_chat::give_up_call(&self.http, &self.session, &self.person, call).await;
        end
    }

    async fn be_called(&mut self, invitation: &Invitation) -> CallEnd {
        let call = invitation.meeting.call;
        let _ = im_chat::tell_ringing(&self.http, &self.session, &self.person, call).await;
        let deadline = tokio::time::Instant::now() + RINGS_FOR;
        // No packet leaves before somebody has picked up: the caller names the relays.
        loop {
            tokio::select! {
                order = self.orders.recv() => match order {
                    Some(Order::Accept) => break,
                    None | Some(Order::HangUp) => {
                        let _ = im_chat::decline_call(&self.http, &self.session, invitation, false).await;
                        return CallEnd::Declined;
                    }
                    Some(Order::Mute(muted)) => self.change(|active| active.state.muted = muted),
                    Some(Order::Show(shows)) => self.wish(shows),
                    Some(Order::Tape(_)) => {}
                    Some(Order::News(CallNews::Over(_))) => return CallEnd::GivenUp,
                    Some(Order::News(CallNews::Accepted { .. } | CallNews::Refused { .. })) => return CallEnd::Elsewhere,
                    Some(Order::News(_) | Order::Hold(_)) => {}
                },
                () = sleep_until(deadline) => return CallEnd::NoAnswer,
            }
        }
        self.step(CallStep::Connecting);
        let ready = match load_speech().await {
            Ok(speech) => {
                let way = Way::reach(&invitation.meeting, false, self.through).await;
                way.map(|way| (speech, way)).ok_or(CallEnd::Lost)
            }
            Err(_) => Err(CallEnd::NoDevice),
        };
        let (speech, way) = match ready {
            Ok(ready) if !self.has_hung_up() => ready,
            other => {
                let _ = im_chat::decline_call(&self.http, &self.session, invitation, false).await;
                return other.err().unwrap_or(CallEnd::Declined);
            }
        };
        let answered = im_chat::accept_call(&self.http, &self.session, invitation, way.relay).await;
        if answered.is_err() {
            return CallEnd::Lost;
        }
        self.talk(speech, way, call, invitation.is_video).await
    }

    /// Before anybody has picked up, the camera stays off.
    fn wish(&mut self, view: Option<View>) {
        self.shows = view;
        let showing = if view.is_some() {
            Showing::Preparing
        } else {
            Showing::Off
        };
        self.change(|active| {
            active.state.showing = showing;
            active.state.shows_screen = matches!(view, Some(View::Screen(_)));
        });
    }

    /// Nothing is shown any more, or not yet.
    async fn stop_showing(&mut self, way: &mut Way, call: u32, showing: Showing) {
        self.wish(None);
        self.change(|active| active.state.showing = showing);
        self.tell_of_studio(None);
        way.tell_camera(false).await;
        self.tell_devices(call, false);
        self.tell_of_screen(call);
    }

    /// Lets the other side know when a screen begins or ends. The picture does not wait for it.
    fn tell_of_screen(&mut self, call: u32) {
        let is_screen = matches!(self.shows, Some(View::Screen(_)));
        if std::mem::replace(&mut self.told_of_screen, is_screen) == is_screen {
            return;
        }
        let (http, session, person) =
            (self.http.clone(), self.session.clone(), self.person.clone());
        tokio::spawn(async move {
            let _ = im_chat::tell_of_screen(&http, &session, &person, call, is_screen).await;
        });
    }

    fn has_hung_up(&mut self) -> bool {
        while let Ok(order) = self.orders.try_recv() {
            match order {
                Order::HangUp | Order::News(CallNews::Over(_)) => return true,
                Order::Mute(muted) => self.change(|active| active.state.muted = muted),
                Order::Show(shows) => self.wish(shows),
                _ => {}
            }
        }
        self.orders.is_closed() && self.orders.is_empty()
    }

    async fn talk(&mut self, speech: Speech, mut way: Way, call: u32, is_video: bool) -> CallEnd {
        self.step(CallStep::Connecting);
        log::info!("call: picked up");
        let end = self.converse(speech, &mut way, call, is_video).await;
        if let Some(calls) = self.calls.upgrade() {
            *lock(&calls.own_window) = None;
        }
        // Whoever has hung up needs not be told.
        if end != Ending::Theirs {
            let _ = im_chat::hang_up_call(&self.http, &self.session, &self.person, call).await;
        }
        way.leave().await;
        match end {
            Ending::Ours | Ending::Theirs => CallEnd::HungUp,
            Ending::Lost => CallEnd::Lost,
            Ending::NoDevice => CallEnd::NoDevice,
        }
    }

    #[allow(clippy::too_many_lines)] // One place where everything that happens during a call comes together.
    async fn converse(
        &mut self,
        speech: Speech,
        way: &mut Way,
        call: u32,
        mut is_video: bool,
    ) -> Ending {
        let sound = self.sound;
        let opened = spawn_blocking(move || {
            let talk = Talk::start(sound, &speech).ok()?;
            Some((talk, speech.encoder().ok()?, speech.decoder().ok()?))
        });
        let Ok(Some((mut talk, encoder, decoder))) = opened.await else {
            return Ending::NoDevice;
        };
        let mut lines = Lines::new(encoder, decoder);
        let window = match self.calls.upgrade() {
            Some(calls) => calls.open_window(),
            None => return Ending::Ours,
        };
        let mut sight = Sight::new(window.clone());
        let mut own = OwnPictures::new(lines.sender.source());
        let mut opening: Option<JoinHandle<Result<Studio, NotShown>>> = None;
        if let Some(view) = self.shows {
            self.wish(Some(view));
            opening = self.open_studio(view);
        }
        way.tell_camera(false).await;
        let mut recorder = None;
        let mut ours = Ours::default();
        let muted = self
            .calls
            .upgrade()
            .and_then(|calls| calls.state())
            .is_some_and(|state| state.muted);
        talk.mute(muted);
        let mut held = false;
        let mut frames = every(FRAME);
        let mut reports = every(REPORT_EVERY);
        // Tells them how fast the way is, or they send their picture as if it were slow.
        let mut arrivals = Arrivals::default();
        let mut acknowledges = every(ACKNOWLEDGE_EVERY);
        let begun = Instant::now();
        let mut pings = every(PING_EVERY);
        let mut heard = Instant::now();
        let mut looks = every(LOOK_EVERY);
        let mut search: Option<JoinHandle<Found>> = None;
        log::info!(
            "call: the devices are open, a microphone {}",
            talk.has_microphone()
        );
        loop {
            tokio::select! {
                order = self.orders.recv() => match order {
                    None | Some(Order::HangUp) => return Ending::Ours,
                    Some(Order::News(CallNews::Over(_))) => return Ending::Theirs,
                    Some(Order::Mute(muted)) => {
                        talk.mute(muted || held);
                        self.change(|active| active.state.muted = muted);
                        self.tell_devices(call, own.studio.is_some() && !held);
                    }
                    Some(Order::Hold(wanted)) if wanted != held => {
                        held = wanted;
                        self.change(|active| active.state.held = held);
                        let muted = self.calls.upgrade().and_then(|calls| calls.state()).is_some_and(|state| state.muted);
                        talk.mute(muted || held);
                        if let Some(studio) = own.studio.as_ref().filter(|_| !held) {
                            // They have missed what the next picture builds on.
                            studio.begin_anew();
                        }
                        way.tell_camera(own.studio.is_some() && !held).await;
                        self.tell_devices(call, own.studio.is_some() && !held);
                        self.tell_of_hold(held);
                    }
                    Some(Order::Show(Some(view))) if self.shows != Some(view) => {
                        self.wish(Some(view));
                        if let Some(studio) = &own.studio {
                            studio.turn_to(view);
                            self.change(|active| active.state.showing = Showing::On);
                            self.tell_of_screen(call);
                        } else {
                            opening = self.open_studio(view);
                        }
                    }
                    Some(Order::Show(None)) => {
                        opening = None;
                        own.studio = None;
                        self.stop_showing(way, call, Showing::Off).await;
                    }
                    Some(Order::Tape(Some(base))) if recorder.is_none() => {
                        recorder = self.start_recorder(base, &window);
                    }
                    Some(Order::Tape(None)) => {
                        // It writes the end of the file.
                        let ended = recorder.take();
                        let _ = spawn_blocking(move || drop(ended)).await;
                        self.mark();
                    }
                    Some(Order::News(CallNews::Microphone { on, .. })) => {
                        self.change(|active| active.state.silent_there = !on);
                    }
                    // Its last picture would stand there as if nothing moved.
                    Some(Order::News(CallNews::Camera { on: false, .. })) => window.close(),
                    Some(Order::News(CallNews::WantsPictures(_))) => {
                        // Without an answer their side gives up and says that we are too old for it.
                        is_video = true;
                        self.agree_to_pictures(call);
                    }
                    Some(_) => {}
                },
                opened = async { opening.as_mut().expect("it is there").await }, if opening.is_some() => {
                    opening = None;
                    match opened.unwrap_or(Err(NotShown::NoCamera)) {
                        Ok(studio) => {
                            self.tell_of_studio(Some(studio.window()));
                            own.studio = Some(studio);
                            self.change(|active| active.state.showing = Showing::On);
                            if !std::mem::replace(&mut is_video, true) {
                                self.agree_to_pictures(call);
                            }
                            way.tell_camera(true).await;
                            self.tell_devices(call, true);
                            self.tell_of_screen(call);
                        }
                        Err(why) => {
                            log::info!("call: nothing to show: {why:?}");
                            self.wish(None);
                            self.change(|active| active.state.showing = Showing::Failed(why));
                        }
                    }
                }
                made = async { own.studio.as_mut().expect("it is there").next().await }, if own.studio.is_some() => {
                    let Some((picture, time)) = made else {
                        own.studio = None;
                        let why = nothing(self.shows.unwrap_or_default());
                        self.stop_showing(way, call, Showing::Failed(why)).await;
                        continue;
                    };
                    if held {
                        continue;
                    }
                    for packet in own.pack(&mut lines.sender, &picture, time) {
                        way.send(relay::picture, &packet).await;
                    }
                }
                _ = frames.tick() => {
                    let mut theirs = lines.next();
                    if held {
                        theirs.fill(0.0);
                    }
                    talk.play(&theirs);
                    if let Some(recorder) = &recorder {
                        Recorder::add(recorder, theirs, ours.next());
                    }
                    while let Some(frame) = talk.take() {
                        if recorder.is_some() {
                            ours.put(frame);
                        }
                        way.send(relay::sound, &lines.pack(&frame)).await;
                    }
                    sight.advance();
                    for report in sight.reports(lines.sender.source()) {
                        way.send(relay::picture_report, &report).await;
                    }
                    let seen = window.size();
                    let own_seen = own.studio.as_ref().and_then(|studio| studio.window().size());
                    let silent = heard.elapsed();
                    if silent > SILENT_FOR {
                        return Ending::Lost;
                    }
                    let level = talk.level();
                    let weak = lines.is_weak || silent > WEAK_AFTER;
                    let deaf = !talk.has_microphone();
                    self.change(|active| {
                        active.state.level = active.state.level.saturating_sub(24).max(level);
                        active.state.weak = weak && active.since.is_some();
                        active.state.deaf = deaf;
                        active.state.sight = seen;
                        active.state.own_sight = own_seen;
                    });
                }
                _ = looks.tick(), if search.is_none() => {
                    search = talk.search().map(spawn_blocking);
                }
                found = async { search.as_mut().expect("it is there").await }, if search.is_some() => {
                    search = None;
                    talk.take_over(found.unwrap_or_default());
                }
                _ = reports.tick() => {
                    way.send(relay::report, &lines.report()).await;
                    if own.studio.is_some() {
                        way.send(relay::picture_report, &own.report()).await;
                    }
                    let (_, sent, _) = lines.sender.sent();
                    log::info!(
                        "call: {sent} packets sent, {} got, {} reports got, {} asked for again, {} of 256 lost, {} ms late, {} pictures, {} whole ones asked for, {} of ours, {} unknown",
                        lines.sounds, lines.reports, lines.again, lines.lost, lines.queue.delay_ms(), sight.pictures, sight.wholes_asked, own.pictures, way.unknown
                    );
                }
                _ = acknowledges.tick() => {
                    let them = lines.received.source().unwrap_or(0);
                    while let Some(report) = arrivals.report(lines.sender.source(), them) {
                        way.send(relay::report, &report).await;
                    }
                }
                packet = way.receive() => {
                    if let Received::Media(packet) = &packet
                        && let Some(counter) = rtp::read(packet).and_then(|packet| packet.counter)
                    {
                        let now = u64::try_from(begun.elapsed().as_micros()).unwrap_or(0);
                        arrivals.note(counter, now);
                    }
                    let was_sound = match packet {
                        Received::Media(packet) if sight.take(&packet) => false,
                        Received::Media(packet) => lines.take(&packet),
                        Received::Report(packet) => {
                            let told = rtcp::read(&packet, lines.sender.source());
                            own.hear(&told);
                            for again in own.again(&told.wanted) {
                                way.send(relay::picture, &again).await;
                            }
                            for again in lines.hear(told) {
                                way.send(relay::sound, &again).await;
                            }
                            false
                        }
                        Received::Nothing => continue,
                    };
                    heard = Instant::now();
                    if was_sound {
                        self.change(|active| {
                            active.since.get_or_insert_with(Instant::now);
                            active.state.step = CallStep::Talking;
                        });
                    }
                }
                _ = pings.tick() => way.keep_open().await,
            }
        }
    }
}

impl Course {
    /// Fetches OpenH264 first if it is not here yet.
    fn open_studio(&self, view: View) -> Option<JoinHandle<Result<Studio, NotShown>>> {
        let calls = self.calls.upgrade()?;
        let sound = self.sound;
        Some(tokio::spawn(async move {
            let library = calls.openh264.get().await.ok_or(NotShown::NoCoder)?;
            let opened = spawn_blocking(move || Studio::open(sound, &library, view));
            opened.await.unwrap_or(Err(nothing(view)))
        }))
    }

    fn tell_of_studio(&self, window: Option<Window>) {
        if let Some(calls) = self.calls.upgrade() {
            *lock(&calls.own_window) = window;
        }
    }

    /// Nobody waits for the service with this. The picture goes its own way.
    fn agree_to_pictures(&self, call: u32) {
        let (http, session, person) =
            (self.http.clone(), self.session.clone(), self.person.clone());
        tokio::spawn(async move {
            let _ = im_chat::show_pictures(&http, &session, &person, call).await;
        });
    }

    /// What the other side sees of it is not known. That it hears and sees nothing is told by [`Self::tell_devices`].
    fn tell_of_hold(&self, held: bool) {
        let (http, session, person) =
            (self.http.clone(), self.session.clone(), self.person.clone());
        tokio::spawn(async move {
            let _ = im_chat::tell_of_hold(&http, &session, &person, held).await;
        });
    }

    fn tell_devices(&self, call: u32, shows: bool) {
        let (http, session, person) =
            (self.http.clone(), self.session.clone(), self.person.clone());
        let state = self.calls.upgrade().and_then(|calls| calls.state());
        let muted = state.is_some_and(|state| state.muted || state.deaf || state.held);
        tokio::spawn(async move {
            let _ = im_chat::tell_devices(&http, &session, &person, call, shows, muted).await;
        });
    }

    fn start_recorder(&self, base: PathBuf, theirs: &Window) -> Option<Recorder> {
        let calls = self.calls.upgrade()?;
        *lock(&calls.taping) = Taping {
            seconds: Some(0),
            ..Taping::default()
        };
        let coder = Arc::new(OnceLock::new());
        let (source, waiting) = (calls.openh264.clone(), coder.clone());
        tokio::spawn(async move {
            let library = source.get().await?;
            let loaded = spawn_blocking(move || OpenH264::load(&library)).await;
            waiting.set(loaded.ok()?.ok()?).ok()
        });
        let (own, told) = (calls.own_window.clone(), calls.taping.clone());
        let recorder = Recorder::start(base, coder, theirs.clone(), own, told);
        self.mark();
        recorder
    }

    fn mark(&self) {
        if let Some(calls) = self.calls.upgrade() {
            calls.changes.mark(Change::Call);
        }
    }
}

/// Our pictures on their way out.
struct OwnPictures {
    studio: Option<Studio>,
    sender: picture::Sender,
    /// By their numbers, in case they are wanted again.
    kept: VecDeque<(u16, Vec<u8>)>,
    received: rtcp::Received,
    /// For the log.
    pictures: u32,
}

impl OwnPictures {
    fn new(source: u32) -> Self {
        Self {
            studio: None,
            sender: picture::Sender::new(source, u16::from_le_bytes(random())),
            kept: VecDeque::new(),
            received: rtcp::Received::with_clock(picture::CLOCK),
            pictures: 0,
        }
    }

    fn pack(&mut self, sound: &mut rtp::Sender, picture: &CodedPicture, time: u32) -> Vec<Vec<u8>> {
        self.pictures += 1;
        let packets = self
            .sender
            .next(sound, &picture.bytes, picture.is_whole, time);
        for packet in &packets {
            let number = rtp::read(packet).map_or(0, |packet| packet.sequence);
            self.kept.push_back((number, packet.clone()));
        }
        let over = self.kept.len().saturating_sub(PICTURES_KEPT);
        self.kept.drain(..over);
        packets
    }

    fn again(&self, wanted: &[u16]) -> Vec<Vec<u8>> {
        let kept = |number: &u16| self.kept.iter().find(|(kept, _)| kept == number);
        let wanted = wanted.iter().take(64).filter_map(kept);
        wanted.map(|(_, packet)| packet.clone()).collect()
    }

    fn hear(&self, told: &rtcp::Told) {
        let Some(studio) = &self.studio else { return };
        if told.wants_whole {
            studio.begin_anew();
        }
        if let Some(lost) = told.lost {
            studio.follow(lost);
        }
    }

    fn report(&mut self) -> Vec<u8> {
        rtcp::picture_report(&self.sender, &mut self.received, now())
    }
}

/// Where OpenH264 comes from, and whether it may be used at all.
#[derive(Clone)]
pub(crate) struct CoderSource {
    file: Option<OpenH264File>,
    folder: PathBuf,
    is_allowed: Arc<AtomicBool>,
}

impl CoderSource {
    pub(crate) fn new(file: Option<OpenH264File>, folder: PathBuf) -> Self {
        Self {
            file,
            folder,
            is_allowed: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Cisco wants that the person can switch it off.
    pub(crate) fn allow(&self, is_allowed: bool) {
        self.is_allowed.store(is_allowed, Ordering::Relaxed);
    }

    fn file(&self) -> Option<&OpenH264File> {
        let file = self.file.as_ref();
        file.filter(|_| self.is_allowed.load(Ordering::Relaxed))
    }

    /// So that nobody has to wait for it when they want to be seen. Does nothing if it is here already.
    pub(crate) async fn prepare(self) {
        tokio::time::sleep(PREPARES_AFTER).await;
        self.get().await;
    }

    async fn get(&self) -> Option<PathBuf> {
        self.file()?.get(&self.folder).await.ok()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(PartialEq, Eq)]
enum Ending {
    Ours,
    Theirs,
    Lost,
    NoDevice,
}

/// After a halt of the computer the devices have waited as well, so nothing is made up for.
fn every(time: Duration) -> Interval {
    let mut interval = interval(time);
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    interval
}

async fn load_speech() -> Result<Speech, ErrorCode> {
    let loaded = spawn_blocking(Speech::load).await;
    loaded
        .ok()
        .and_then(Result::ok)
        .ok_or(ErrorCode::Unavailable)
}

/// One that nobody has used lately. The server replaces it anyway.
fn new_number() -> u32 {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u32::try_from(ms % 1_800_000_000).unwrap_or(0) + 100_000_000
}

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Without chance the numbers only begin where everybody expects them.
    let _ = getrandom::fill(&mut bytes);
    bytes
}

/// The way of the sound in both directions, between packets and what can be heard.
struct Lines {
    encoder: SpeechEncoder,
    decoder: SpeechDecoder,
    sender: rtp::Sender,
    /// By their numbers.
    kept: VecDeque<(u16, Vec<u8>)>,
    queue: Queue,
    received: rtcp::Received,
    since: Instant,
    is_weak: bool,
    /// For the log: what has come, what they wanted again, and how much of ours they miss.
    sounds: u32,
    reports: u32,
    again: u32,
    lost: u8,
}

impl Lines {
    fn new(encoder: SpeechEncoder, decoder: SpeechDecoder) -> Self {
        let [a, b, c, d, e, f, g, h, i, j] = random();
        let sender = rtp::Sender::new(
            u32::from_le_bytes([a, b, c, d]),
            u16::from_le_bytes([e, f]),
            u32::from_le_bytes([g, h, i, j]),
        );
        Self {
            encoder,
            decoder,
            sender,
            kept: VecDeque::new(),
            queue: Queue::default(),
            received: rtcp::Received::default(),
            since: Instant::now(),
            is_weak: false,
            sounds: 0,
            reports: 0,
            again: 0,
            lost: 0,
        }
    }

    /// The next 20 ms from the other side.
    fn next(&mut self) -> [f32; SPEECH_FRAME] {
        match self.queue.take() {
            Next::Sound(packet) => self.decoder.decode(&packet),
            Next::Missing {
                following: Some(packet),
            } => self.decoder.recover(&packet),
            Next::Missing { following: None } => self.decoder.conceal(),
            Next::Nothing => [0.0; SPEECH_FRAME],
        }
    }

    fn pack(&mut self, frame: &[f32; SPEECH_FRAME]) -> Vec<u8> {
        let opus = self.encoder.encode(frame);
        let packet = self.sender.next(&opus, self.kept.is_empty());
        let number = rtp::read(&packet).map_or(0, |packet| packet.sequence);
        self.kept.push_back((number, packet.clone()));
        if self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        packet
    }

    /// Whether it was sound.
    fn take(&mut self, packet: &[u8]) -> bool {
        let Some(packet) = rtp::read(packet).filter(|packet| packet.kind == rtp::OPUS) else {
            return false;
        };
        let now = u64::try_from(self.since.elapsed().as_millis()).unwrap_or(0);
        self.received
            .note(packet.source, packet.sequence, packet.timestamp, now);
        self.queue.put(packet.sequence, packet.payload.to_vec());
        self.sounds += 1;
        true
    }

    fn report(&mut self) -> Vec<u8> {
        rtcp::report(&self.sender, &mut self.received, now())
    }

    /// Returns the packets that they want again.
    fn hear(&mut self, told: rtcp::Told) -> Vec<Vec<u8>> {
        self.reports += 1;
        self.again += u32::try_from(told.wanted.len()).unwrap_or(0);
        if let Some(sent_at) = told.sent_at {
            self.received.heard(sent_at, now());
        }
        if let Some(lost) = told.lost {
            self.is_weak = lost >= WEAK_LOSS;
            self.lost = lost;
            let percent = u8::try_from(u32::from(lost) * 100 / 256).unwrap_or(100);
            self.encoder.expect_loss(percent);
        }
        let kept = |number: &u16| self.kept.iter().find(|(kept, _)| kept == number);
        let wanted = told.wanted.iter().take(16).filter_map(kept);
        wanted.map(|(_, packet)| packet.clone()).collect()
    }
}

fn now() -> rtcp::Moment {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    rtcp::Moment::from_unix_ms(u64::try_from(now.as_millis()).unwrap_or(0))
}

enum Received {
    Media(Vec<u8>),
    Report(Vec<u8>),
    /// Something that concerns nobody but the way.
    Nothing,
}

/// The way through a relay that has welcomed us.
struct Way {
    socket: UdpSocket,
    through: Option<SocketAddr>,
    meeting: Meeting,
    we_called: bool,
    relay: Relay,
    token: u32,
    tokens: Vec<Option<u32>>,
    reached: Vec<Reach>,
    buffer: Box<[u8; 2048]>,
    /// How many packets came that make no sense to us.
    unknown: u32,
    /// How often we have told of our camera.
    told: u32,
}

impl Way {
    /// Asks all relays and takes the nearest of those that let us in.
    async fn reach(
        meeting: &Meeting,
        we_called: bool,
        through: Option<SocketAddr>,
    ) -> Option<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.ok()?;
        let count = meeting.relays.len();
        let mut way = Self {
            socket,
            through,
            meeting: meeting.clone(),
            we_called,
            relay: *meeting.relays.first()?,
            token: 0,
            tokens: vec![None; count],
            reached: vec![Reach::default(); count],
            buffer: Box::new([0; 2048]),
            unknown: 0,
            told: 0,
        };
        let begun = Instant::now();
        let mut asked = 0;
        loop {
            // Packets get lost, so both are asked for again until there is an answer.
            if begun.elapsed() >= PING_EVERY * asked {
                asked += 1;
                way.introduce().await;
            }
            let is_enough =
                way.tokens.iter().any(Option::is_some) && begun.elapsed() >= FIRST_ANSWERS;
            if is_enough || begun.elapsed() >= LAST_ANSWER {
                break;
            }
            if let Ok(answer) = timeout(Duration::from_millis(20), way.receive_raw()).await {
                way.note(answer, begun);
            }
        }
        // What we sent for a relay that never answered says nothing about how far away it is.
        let known = |n: &usize| way.tokens[*n].is_some();
        let nearest = (0..count)
            .filter(known)
            .min_by_key(|n| match way.reached[*n].ms {
                0 => u32::MAX,
                ms => ms,
            })?;
        way.take(nearest);
        let known = way.tokens.iter().flatten().count();
        log::info!(
            "call: {known} of {count} relays let us in, the nearest after {} ms",
            way.reached[nearest].ms
        );
        Some(way)
    }

    fn parties(&self) -> Parties<'_> {
        Parties {
            us: self.meeting.us,
            them: self.meeting.them,
            call: self.meeting.call,
            session: &self.meeting.session,
            we_called: self.we_called,
        }
    }

    async fn introduce(&self) {
        let register = relay::register(&self.parties());
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        for (n, relay) in self.meeting.relays.iter().enumerate() {
            self.send_to(&register, relay.sound).await;
            for echo in 0..ECHOES {
                let number = u32::try_from(n).unwrap_or(0) * ECHOES + echo;
                self.send_to(&relay::echo(number, seconds), relay.sound)
                    .await;
            }
        }
    }

    fn note(&mut self, (length, from): (usize, SocketAddr), begun: Instant) {
        let of = |from: SocketAddr| {
            self.meeting
                .relays
                .iter()
                .position(|relay| relay.sound == from)
        };
        match relay::read(&self.buffer[..length]) {
            Some(FromRelay::Registered { token, .. }) => {
                let n = if self.through.is_some() {
                    Some(0)
                } else {
                    of(from)
                };
                if let Some(n) = n {
                    self.tokens[n] = Some(token);
                }
            }
            Some(FromRelay::Echo { number }) => {
                if let Some(reach) = self.reached.get_mut((number / ECHOES) as usize) {
                    reach.answers += 1;
                    if reach.ms == 0 {
                        reach.ms = u32::try_from(begun.elapsed().as_millis())
                            .unwrap_or(1)
                            .max(1);
                    }
                }
            }
            Some(FromRelay::Refused(code)) => log::info!("a relay refuses: {code}"),
            _ => {}
        }
    }

    fn take(&mut self, n: usize) {
        self.relay = self.meeting.relays[n];
        self.token = self.tokens[n].unwrap_or(self.token);
    }

    /// The other side has decided for one.
    fn choose(&mut self, address: Option<SocketAddr>) {
        let relays = self.meeting.relays.iter();
        let chosen = relays
            .zip(&self.tokens)
            .position(|(relay, token)| Some(relay.sound) == address && token.is_some());
        if let Some(n) = chosen {
            self.take(n);
        }
    }

    /// To be done every now and then, or the routers on the way close it.
    async fn keep_open(&self) {
        let ping = relay::ping(&self.parties(), self.token);
        self.send_to(&ping, self.relay.sound).await;
        if self.relay.reports != self.relay.sound {
            self.send_to(&ping, self.relay.reports).await;
        }
    }

    /// Twice, because one may get lost and nobody answers.
    async fn tell_camera(&mut self, is_on: bool) {
        self.told += 1;
        let packet = relay::camera(&self.parties(), self.token, self.told, is_on);
        for _ in 0..2 {
            self.send_to(&packet, self.relay.sound).await;
        }
    }

    async fn send(&self, wrap: fn(u32, &[u8]) -> Vec<u8>, packet: &[u8]) {
        self.send_to(&wrap(self.token, packet), self.relay.sound)
            .await;
    }

    /// Nobody waits for a packet, and nobody misses one: a failure is a packet lost on its way.
    async fn send_to(&self, packet: &[u8], address: SocketAddr) {
        let _ = self
            .socket
            .send_to(packet, self.through.unwrap_or(address))
            .await;
    }

    async fn receive_raw(&mut self) -> (usize, SocketAddr) {
        loop {
            // Windows tells here that something sent before could not be delivered.
            if let Ok(received) = self.socket.recv_from(&mut self.buffer[..]).await {
                return received;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    async fn receive(&mut self) -> Received {
        let (length, from) = self.receive_raw().await;
        let relay = self.relay;
        let is_ours = self.through.is_some() || [relay.sound, relay.reports].contains(&from);
        match relay::read(&self.buffer[..length]).filter(|_| is_ours) {
            Some(FromRelay::Media(packet)) => Received::Media(packet.to_vec()),
            Some(FromRelay::Report(packet)) => Received::Report(packet.to_vec()),
            Some(_) => Received::Nothing,
            None => {
                self.unknown += 1;
                Received::Nothing
            }
        }
    }

    async fn leave(&self) {
        self.send_to(&relay::hang_up(&self.parties()), self.relay.sound)
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoWaker;

    impl crate::Waker for NoWaker {
        fn wake(&self) {}
    }

    #[test]
    fn whatever_overtakes_what_it_stops_ringing_in_the_end() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let changes = Arc::new(ChangeSet::new(Arc::new(NoWaker)));
        let calls = Calls::new(
            changes,
            Output::Nowhere,
            None,
            CoderSource::new(None, PathBuf::new()),
            runtime.handle().clone(),
        );
        let calls = Arc::new(calls);
        for _ in 0..200 {
            let _orders = calls
                .begin(AccountId::random(), "1", true, false, Some(1))
                .unwrap();
            calls.change(|active| active.state.step = CallStep::Connecting);
            calls.change(|active| active.state.step = CallStep::Over(CallEnd::HungUp));
        }
        // Every one of them has had its turn.
        drop(runtime);
        assert_eq!(calls.bell.now(), None);
    }
}
