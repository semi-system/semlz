//! The course of a call, from the first ring to the end. Several may ring at once, for all accounts together, but
//! people only talk in one of them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use im_call::feedback::Arrivals;
use im_call::order::{Next, Order as Queue};
use im_call::relay::{self, FromRelay, Parties};
use im_call::{picture, rtcp, rtp};
use im_chat::{
    CallNews, CallResult, Called, Invitation, MOST_IN_ROOM, Meeting, Partner, Reach, Relay, Room,
};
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
use crate::faces::{Faces, Windows, our_quality};
use crate::sight::{Sight, Window};
use crate::studio::{NotShown, Studio, nothing};
use crate::tape::{Dress, Ours, Recorder, Taping, Theirs, Tile};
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
/// How long the other side gets to learn that a call is over, before something else goes on.
const LAST_WORDS: Duration = Duration::from_secs(3);
/// Seconds before the report of a call is sent again, if there is no connection.
const REPORT_AGAIN: [u64; 7] = [1, 1, 2, 3, 5, 8, 13];
/// So many packets that make no sense are described in the log.
const UNKNOWN_LOGGED: u32 = 20;
/// Whoever calls while so many others already do is told that we are busy.
const MOST_RINGING: usize = 8;
/// So many calls are remembered, because an invitation may come more than once.
const REMEMBERED: usize = 32;
/// More people than that never speak at once, and nobody could follow them.
const MOST_VOICES: usize = 16;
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

/// A call in a group has more people than the one who calls.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallRoom {
    /// The conversation, or empty if nobody knows which one.
    pub group: String,
    /// Who takes part beside us.
    pub others: Vec<CallPartner>,
    /// The service has not let the last ones in who were asked.
    pub could_not_add: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallPartner {
    /// Tells them from the others in this call.
    pub id: u32,
    /// Empty if nobody knows them.
    pub person: String,
    /// Their microphone is off.
    pub is_silent: bool,
    /// The size of their picture, if there is one.
    pub sight: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallState {
    /// Tells it from the others, see [`Engine::pick_call`](crate::Engine::pick_call).
    pub number: u64,
    pub account: AccountId,
    /// The other side, or whoever calls a group.
    pub person: String,
    pub room: Option<CallRoom>,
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
    /// Asks these people into the room as well.
    Add(Vec<String>),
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
    /// Whether calls in groups ring here.
    takes_rooms: AtomicBool,
    /// For tests: everything for a relay goes there.
    through: Option<SocketAddr>,
    /// In the order in which they began. One that is over only stays if there is no other.
    all: Mutex<Vec<Active>>,
    begun: AtomicU64,
    /// By the numbers of the service.
    known: Mutex<VecDeque<u32>>,
    /// Where the pictures of this call are shown.
    window: Mutex<Window>,
    /// Those of everybody in a room.
    faces: Windows,
    /// How they look without a picture, for a recording.
    dresses: Mutex<HashMap<u32, Arc<Dress>>>,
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
            takes_rooms: AtomicBool::new(false),
            through,
            all: Mutex::default(),
            begun: AtomicU64::new(0),
            known: Mutex::default(),
            window: Mutex::default(),
            faces: Windows::default(),
            dresses: Mutex::default(),
            own_window: Arc::default(),
            taping: Arc::default(),
            openh264,
            bell: Bell::new(sound),
            runtime,
        }
    }

    /// The one going on, or else the first that rings here, or how the last one has ended.
    pub(crate) fn state(&self) -> Option<CallState> {
        let all = self.lock();
        let active = front(&all)?;
        let mut state = active.state.clone();
        if let (Some(since), CallStep::Talking) = (active.since, state.step) {
            state.talked = since.elapsed();
        }
        state.taping = lock(&self.taping).clone();
        Some(state)
    }

    /// Everybody who waits for us to pick up, also while we are talking.
    pub(crate) fn ringing(&self) -> Vec<CallState> {
        let all = self.lock();
        let ringing = all.iter().filter(|active| active.rings_here());
        ringing.map(|active| active.state.clone()).collect()
    }

    /// Picks up one of those that ring. Whatever goes on ends before that, and the others go on ringing without a sound.
    pub(crate) fn pick(self: &Arc<Self>, number: u64) {
        let (wanted, before) = {
            let mut all = self.lock();
            let going = all.iter().find(|active| active.goes_on());
            let before = going.map(|active| active.orders.clone());
            let wanted = all.iter_mut().find(|active| active.state.number == number);
            let Some(wanted) = wanted.filter(|active| active.rings_here()) else {
                return;
            };
            wanted.state.step = CallStep::Connecting;
            (wanted.orders.clone(), before)
        };
        self.ring();
        self.changes.mark(Change::Call);
        self.runtime.spawn(async move {
            if let Some(before) = before {
                // Both use the same devices.
                let _ = before.send(Order::HangUp);
                let _ = timeout(LAST_WORDS, before.closed()).await;
            }
            let _ = wanted.send(Order::Accept);
        });
    }

    /// Does not want one of those that ring.
    pub(crate) fn decline(&self, number: u64) {
        let all = self.lock();
        let ringing = all.iter().filter(|active| active.rings_here());
        for active in ringing.filter(|active| active.state.number == number) {
            let _ = active.orders.send(Order::HangUp);
        }
    }

    pub(crate) fn take_picture(&self) -> Option<FilmPicture> {
        self.window().take()
    }

    pub(crate) fn take_partner_picture(&self, partner: u32) -> Option<FilmPicture> {
        self.faces.of(partner)?.take()
    }

    /// `card` stands for somebody in a room who is not seen, and `label` is their name.
    pub(crate) fn dress(&self, partner: u32, card: FilmPicture, label: FilmPicture) {
        let dress = Arc::new(Dress { card, label });
        lock(&self.dresses).insert(partner, dress);
    }

    /// Everybody in the room, in the order of the window.
    fn tiles(&self) -> Vec<Tile> {
        let room = self.state().and_then(|state| state.room);
        let others = room.map_or_else(Vec::new, |room| room.others);
        let tile = |id: u32| Tile {
            seen: self.faces.of(id).and_then(|window| window.look()),
            dress: lock(&self.dresses).get(&id).cloned(),
        };
        others.iter().map(|partner| tile(partner.id)).collect()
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
        let mut all = self.lock();
        let before = all.len();
        all.retain(|active| !active.is_over());
        if all.len() < before {
            drop(all);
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

    pub(crate) fn take_rooms(&self, are_taken: bool) {
        self.takes_rooms.store(are_taken, Ordering::Relaxed);
    }

    pub(crate) fn show(&self, view: Option<View>) -> Result<(), ErrorCode> {
        self.order(Order::Show(view))
    }

    /// Only in a group.
    pub(crate) fn add(&self, people: Vec<String>) -> Result<(), ErrorCode> {
        self.order(Order::Add(people))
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

    /// Not in a group.
    pub(crate) fn hold(&self, held: bool) -> Result<(), ErrorCode> {
        if front(&self.lock()).is_some_and(|active| active.state.room.is_some()) {
            return Err(ErrorCode::Unavailable);
        }
        self.order(Order::Hold(held))
    }

    fn order(&self, order: Order) -> Result<(), ErrorCode> {
        let all = self.lock();
        let sent = front(&all).map(|active| active.orders.send(order).is_ok());
        sent.filter(|sent| *sent)
            .map(|_| ())
            .ok_or(ErrorCode::NotFound)
    }

    /// Ends every call of this account, or of any, and waits a moment until the other side knows.
    pub(crate) async fn end_for(&self, account: Option<AccountId>) {
        let ended: Vec<_> = {
            let all = self.lock();
            let theirs = all.iter().filter(|active| {
                !active.is_over() && account.is_none_or(|account| account == active.state.account)
            });
            theirs.map(|active| active.orders.clone()).collect()
        };
        for orders in &ended {
            let _ = orders.send(Order::HangUp);
        }
        let all_ended = async {
            for orders in &ended {
                orders.closed().await;
            }
        };
        let _ = timeout(LAST_WORDS, all_ended).await;
    }

    pub(crate) fn start(
        self: &Arc<Self>,
        account: &Arc<Account>,
        person: &str,
        shows: bool,
    ) -> Result<(), ErrorCode> {
        let session = account.session()?;
        let begun = self
            .begin(account.id, person, false, shows, None, None)
            .ok_or(ErrorCode::Rejected)?;
        let mut course = Course::new(self, account, session, person, begun);
        course.shows = shows.then_some(View::Camera);
        tokio::spawn(course.run(None));
        Ok(())
    }

    /// Fails with `Rejected` as well if calls in groups are not wanted, and with `NotFound` for nobody or too many.
    pub(crate) fn start_room(
        self: &Arc<Self>,
        account: &Arc<Account>,
        called: GroupToCall,
    ) -> Result<(), ErrorCode> {
        if !(1..MOST_IN_ROOM).contains(&called.people.len()) {
            return Err(ErrorCode::NotFound);
        }
        let session = account.session()?;
        let room = CallRoom {
            group: called.group.clone(),
            ..CallRoom::default()
        };
        let takes = self.takes_rooms.load(Ordering::Relaxed);
        let begun = takes
            .then(|| self.begin(account.id, "", false, called.is_video, None, Some(room)))
            .flatten()
            .ok_or(ErrorCode::Rejected)?;
        let mut course = Course::new(self, account, session, "", begun);
        course.shows = called.is_video.then_some(View::Camera);
        course.called = Some(called);
        tokio::spawn(course.run(None));
        Ok(())
    }

    /// Something has come over the socket of an account.
    pub(crate) fn hear(self: &Arc<Self>, account: &Arc<Account>, news: CallNews) {
        let CallNews::Invited(invitation) = news else {
            let all = self.lock();
            let meant = all.iter().find(|active| {
                active.state.account == account.id && active.call == Some(call_of(&news))
            });
            if let Some(active) = meant {
                let _ = active.orders.send(Order::News(news));
            }
            return;
        };
        let quiet = self
            .quiet
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&account.id);
        let is_unwanted = invitation.room.is_some() && !self.takes_rooms.load(Ordering::Relaxed);
        if quiet || is_unwanted {
            return; // Not even a no, or the phone would stop ringing.
        }
        let Ok(session) = account.session() else {
            return;
        };
        let call = invitation.meeting.call;
        // One from another of our accounts, which is called in this very application.
        if self.lock().iter().any(|active| active.call == Some(call)) {
            return;
        }
        {
            // It comes more than once, and to everybody in a group.
            let mut known = lock(&self.known);
            if known.contains(&call) {
                return;
            }
            known.push_back(call);
            let over = known.len().saturating_sub(REMEMBERED);
            known.drain(..over);
        }
        let is_video = invitation.is_video;
        let room = invitation.room.as_ref().map(|room| CallRoom {
            group: room.group.clone(),
            ..CallRoom::default()
        });
        let is_room = room.is_some();
        let caller = &invitation.caller;
        let begun = self.begin(account.id, caller, true, is_video, Some(call), room);
        let Some(begun) = begun else {
            if is_room {
                return; // The others go on without us, and the phone may still ring.
            }
            let http = account.http.clone();
            tokio::spawn(
                async move { im_chat::decline_call(&http, &session, &invitation, true).await },
            );
            return;
        };
        let mut course = Course::new(self, account, session, &invitation.caller, begun);
        course.room = invitation.room.clone();
        course.meeting = Some(invitation.meeting.clone());
        tokio::spawn(course.run(Some(invitation)));
    }

    /// `None` if there is one already. Others may ring at the same time.
    fn begin(
        self: &Arc<Self>,
        account: AccountId,
        person: &str,
        incoming: bool,
        is_video: bool,
        call: Option<u32>,
        room: Option<CallRoom>,
    ) -> Option<(u64, UnboundedReceiver<Order>)> {
        let (orders, taken) = unbounded_channel();
        let mut all = self.lock();
        all.retain(|active| !active.is_over());
        if all.len() >= if incoming { MOST_RINGING } else { 1 } {
            return None;
        }
        if all.is_empty() {
            *lock(&self.taping) = Taping::default();
            lock(&self.dresses).clear();
        }
        let number = self.begun.fetch_add(1, Ordering::Relaxed) + 1;
        all.push(Active {
            state: CallState {
                number,
                account,
                person: person.into(),
                room,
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
        drop(all);
        self.ring();
        self.changes.mark(Change::Call);
        // Better to learn of it while it rings than when somebody asks whether we are there.
        let calls = self.clone();
        self.runtime.spawn_blocking(move || {
            if !has_microphone(calls.sound) {
                calls.change(number, |active| active.state.deaf = true);
            }
        });
        Some((number, taken))
    }

    /// Tells the interface if anything but the level is different.
    fn change(self: &Arc<Self>, number: u64, change: impl FnOnce(&mut Active)) {
        let quiet = |state: &CallState| CallState {
            level: 0,
            ..state.clone()
        };
        let (before, after) = {
            let mut all = self.lock();
            let Some(n) = all.iter().position(|active| active.state.number == number) else {
                return;
            };
            let active = &mut all[n];
            let before = quiet(&active.state);
            change(active);
            let after = quiet(&active.state);
            // How it ended is less important than who else is there.
            if active.is_over() && all.len() > 1 {
                all.remove(n);
            }
            (before, after)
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
        let all = self.lock();
        let state = &front(&all)?.state;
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

    fn lock(&self) -> MutexGuard<'_, Vec<Active>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Active {
    fn is_over(&self) -> bool {
        matches!(self.state.step, CallStep::Over(_))
    }

    /// Somebody waits for us to pick up.
    fn rings_here(&self) -> bool {
        self.state.incoming && self.state.step == CallStep::Ringing
    }

    fn goes_on(&self) -> bool {
        !self.is_over() && !self.rings_here()
    }
}

/// The one that somebody is busy with, or else should look at.
fn front(all: &[Active]) -> Option<&Active> {
    let going = all.iter().find(|active| active.goes_on());
    let ringing = || all.iter().find(|active| active.rings_here());
    going.or_else(ringing).or(all.last())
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
        | CallNews::Camera { call, .. }
        | CallNews::Partners { call, .. } => *call,
    }
}

/// A group that we want to call, and who of it.
pub(crate) struct GroupToCall {
    pub(crate) group: String,
    pub(crate) name: String,
    pub(crate) avatar: String,
    pub(crate) people: Vec<String>,
    /// They are to see us.
    pub(crate) is_video: bool,
}

impl GroupToCall {
    fn as_called(&self) -> Called<'_> {
        Called {
            group: &self.group,
            name: &self.name,
            avatar: &self.avatar,
            people: &self.people,
            is_video: self.is_video,
        }
    }
}

/// Everything about one call that nobody else needs to know.
struct Course {
    calls: Weak<Calls>,
    /// Which of the calls it is.
    number: u64,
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
    /// Only in a group, with everybody that we have heard of.
    room: Option<Room>,
    meeting: Option<Meeting>,
    /// Only for one that we have begun.
    called: Option<GroupToCall>,
}

impl Course {
    fn new(
        calls: &Arc<Calls>,
        account: &Account,
        session: Arc<AuthorizedSession>,
        person: &str,
        (number, orders): (u64, UnboundedReceiver<Order>),
    ) -> Self {
        Self {
            calls: Arc::downgrade(calls),
            number,
            through: calls.through,
            sound: calls.sound,
            http: account.http.clone(),
            session,
            person: person.into(),
            orders,
            shows: None,
            told_of_screen: false,
            busy_there: false,
            room: None,
            meeting: None,
            called: None,
        }
    }

    async fn run(mut self, invitation: Option<Box<Invitation>>) {
        let end = match &invitation {
            None if self.called.is_some() => self.call_room().await,
            None => self.call().await,
            Some(invitation) => self.be_called(invitation).await,
        };
        log::info!("a call has ended: {end:?}");
        let mut report = None;
        let mut began_ms = 0;
        self.change(|active| {
            if let Some(since) = active.since {
                active.state.talked = since.elapsed();
                let began = SystemTime::now().checked_sub(active.state.talked);
                let began = began.and_then(|began| began.duration_since(UNIX_EPOCH).ok());
                began_ms = began.map_or(0, |began| u64::try_from(began.as_millis()).unwrap_or(0));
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
                let told = match self.room.as_ref().zip(self.called.as_ref()) {
                    Some((room, called)) => {
                        let people = &called.people;
                        im_chat::report_room(http, session, call, room, people, result, began_ms)
                            .await
                    }
                    None => {
                        im_chat::report_call(http, session, &self.person, call, by_us, result).await
                    }
                };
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
        if self.room.is_some() && self.called.is_none() {
            return None; // Whoever calls a group writes that down.
        }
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
            calls.change(self.number, change);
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
        let Some(mut way) = Way::reach(&meeting, true, false, self.through).await else {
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

    async fn call_room(&mut self) -> CallEnd {
        let Ok(speech) = load_speech().await else {
            return CallEnd::NoDevice;
        };
        let (http, session) = (self.http.clone(), self.session.clone());
        let Some(called) = self.called.as_ref() else {
            return CallEnd::Refused;
        };
        let invited = called.people.len();
        let asked = im_chat::ask_for_room(&http, &session, called.as_called(), new_number()).await;
        let (meeting, room) = match asked {
            Ok(asked) => asked,
            Err(ErrorCode::Rejected) => return CallEnd::Refused,
            Err(_) => return CallEnd::Lost,
        };
        let (call, us) = (meeting.call, meeting.us);
        self.change(|active| active.call = Some(call));
        self.room = Some(room);
        self.meeting = Some(meeting.clone());
        let Some(way) = Way::reach(&meeting, true, true, self.through).await else {
            return CallEnd::Lost;
        };
        if self.has_hung_up() {
            return CallEnd::GivenUp;
        }
        let Some((room, called)) = self.room.as_ref().zip(self.called.as_ref()) else {
            return CallEnd::Refused;
        };
        let called = called.as_called();
        match im_chat::invite_to_room(&http, &session, called, &meeting, room, way.relay).await {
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
                    Some(Order::News(CallNews::Rings(_))) => self.step(CallStep::Ringing),
                    Some(Order::News(CallNews::Partners { people, .. })) => {
                        if self.meet(people, us) > 0 {
                            return self.talk(speech, way, call, false).await;
                        }
                        let known = self.room.iter().flat_map(|room| &room.people);
                        let refused = known.filter(|partner| partner.takes_part == Some(false));
                        if refused.count() >= invited {
                            break CallEnd::Declined;
                        }
                    }
                    Some(Order::News(CallNews::Over(_))) => return CallEnd::Declined,
                    Some(_) => {}
                },
                () = sleep_until(deadline) => break CallEnd::NoAnswer,
                _ = pings.tick() => way.keep_open().await,
            }
        };
        way.leave().await;
        if let Some(room) = &self.room {
            let _ = im_chat::give_up_room(&http, &session, call, room).await;
        }
        end
    }

    async fn be_called(&mut self, invitation: &Invitation) -> CallEnd {
        let call = invitation.meeting.call;
        let us = invitation.meeting.us;
        let (http, session) = (&self.http, &self.session);
        let _ = match &self.room {
            Some(room) => im_chat::ring_in_room(http, session, call, room).await,
            None => im_chat::tell_ringing(http, session, &self.person, call).await,
        };
        // Whoever calls is there, whatever else was said.
        let host = |id| Partner {
            id,
            takes_part: Some(true),
            ..Partner::default()
        };
        self.meet(vec![host(invitation.meeting.them)], us);
        let deadline = tokio::time::Instant::now() + RINGS_FOR;
        // No packet leaves before somebody has picked up: the caller names the relays.
        loop {
            tokio::select! {
                order = self.orders.recv() => match order {
                    Some(Order::Accept) => break,
                    None | Some(Order::HangUp) => {
                        self.decline(invitation).await;
                        return CallEnd::Declined;
                    }
                    Some(Order::News(CallNews::Partners { people, .. })) => {
                        if people.iter().any(|partner| partner.id == us && partner.takes_part.is_some()) {
                            return CallEnd::Elsewhere;
                        }
                        if self.meet(people, us) == 0 {
                            return CallEnd::GivenUp;
                        }
                    }
                    Some(Order::Mute(muted)) => self.change(|active| active.state.muted = muted),
                    Some(Order::Show(shows)) => self.wish(shows),
                    Some(Order::Tape(_)) => {}
                    Some(Order::News(CallNews::Over(_))) => return CallEnd::GivenUp,
                    Some(Order::News(CallNews::Accepted { .. } | CallNews::Refused { .. })) => return CallEnd::Elsewhere,
                    Some(Order::News(_) | Order::Hold(_) | Order::Add(_)) => {}
                },
                () = sleep_until(deadline) => return CallEnd::NoAnswer,
            }
        }
        self.step(CallStep::Connecting);
        let ready = match load_speech().await {
            Ok(speech) => {
                let is_room = self.room.is_some();
                let way = Way::reach(&invitation.meeting, false, is_room, self.through).await;
                way.map(|way| (speech, way)).ok_or(CallEnd::Lost)
            }
            Err(_) => Err(CallEnd::NoDevice),
        };
        let (speech, way) = match ready {
            Ok(ready) if !self.has_hung_up() => ready,
            other => {
                self.decline(invitation).await;
                return other.err().unwrap_or(CallEnd::Declined);
            }
        };
        let (http, session) = (&self.http, &self.session);
        let answered = match &self.room {
            Some(room) => im_chat::answer_room(http, session, call, room, true).await,
            None => im_chat::accept_call(http, session, invitation, way.relay).await,
        };
        if answered.is_err() {
            return CallEnd::Lost;
        }
        self.talk(speech, way, call, invitation.is_video).await
    }

    async fn decline(&self, invitation: &Invitation) {
        let (http, session) = (&self.http, &self.session);
        let _ = match &self.room {
            Some(room) => {
                im_chat::answer_room(http, session, invitation.meeting.call, room, false).await
            }
            None => im_chat::decline_call(http, session, invitation, false).await,
        };
    }

    /// Keeps what was told about those in the room. Returns how many take part beside us, or 1 if this is no room.
    fn meet(&mut self, told: Vec<Partner>, us: u32) -> usize {
        let Some(room) = &mut self.room else { return 1 };
        for partner in told.into_iter().filter(|partner| partner.id != us) {
            match room.people.iter_mut().find(|known| known.id == partner.id) {
                Some(known) => {
                    known.person = partner.person.or(known.person.take());
                    known.takes_part = partner.takes_part.or(known.takes_part);
                    known.is_silent = partner.is_silent.or(known.is_silent);
                }
                None => room.people.push(partner),
            }
        }
        let others = room
            .people
            .iter()
            .filter(|partner| partner.id != us && partner.takes_part == Some(true));
        let faces = self.calls.upgrade().map(|calls| calls.faces.clone());
        let sight = |id: u32| faces.as_ref()?.of(id)?.size();
        let others: Vec<CallPartner> = others
            .map(|partner| CallPartner {
                id: partner.id,
                sight: sight(partner.id),
                person: partner.person.clone().unwrap_or_default(),
                is_silent: partner.is_silent.unwrap_or(false),
            })
            .collect();
        let count = others.len();
        self.change(|active| {
            if let Some(room) = &mut active.state.room {
                room.others = others;
            }
        });
        count
    }

    /// The relay knows best who is there.
    fn meet_all(&mut self, there: &[u32], us: u32) {
        let known = self.room.iter().flat_map(|room| &room.people);
        let gone = known
            .map(|partner| partner.id)
            .filter(|id| !there.contains(id));
        let told = gone
            .map(|id| (id, false))
            .chain(there.iter().map(|id| (*id, true)));
        let told = told.map(|(id, takes_part)| Partner {
            id,
            takes_part: Some(takes_part),
            ..Partner::default()
        });
        let told = told.collect();
        self.meet(told, us);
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
        if std::mem::replace(&mut self.told_of_screen, is_screen) == is_screen
            || self.room.is_some()
        {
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
        let begun = Instant::now();
        let end = self.converse(speech, &mut way, call, is_video).await;
        if let Some(calls) = self.calls.upgrade() {
            *lock(&calls.own_window) = None;
        }
        // Whoever has hung up needs not be told.
        if end != Ending::Theirs {
            let (http, session) = (&self.http, &self.session);
            let _ = match &self.room {
                Some(room) => {
                    let seconds = begun.elapsed().as_secs();
                    im_chat::leave_room(http, session, call, room, seconds).await
                }
                None => im_chat::hang_up_call(http, session, &self.person, call).await,
            };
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
            Some((talk, speech.encoder().ok()?, speech.decoder().ok()?, speech))
        });
        let Ok(Some((mut talk, encoder, decoder, speech))) = opened.await else {
            return Ending::NoDevice;
        };
        let is_room = self.room.is_some();
        let us = way.meeting.us;
        let source = is_room.then_some(us);
        let mut lines = Lines::new(encoder, decoder, is_room.then_some(speech), source);
        let window = match self.calls.upgrade() {
            Some(calls) => calls.open_window(),
            None => return Ending::Ours,
        };
        let mut sight = Sight::new(window.clone());
        let mut own = OwnPictures::new(lines.sender.source(), is_room);
        let windows = self.calls.upgrade().map(|calls| calls.faces.clone());
        let mut faces = Faces::new(windows.unwrap_or_default());
        let mut adding: Option<JoinHandle<Result<Vec<Partner>, ErrorCode>>> = None;
        let mut opening: Option<JoinHandle<Result<Studio, NotShown>>> = None;
        if let Some(view) = self.shows {
            self.wish(Some(view));
            opening = self.open_studio(view);
        }
        if is_room {
            // The others may all be silent, or not there yet.
            self.change(|active| {
                active.since = Some(Instant::now());
                active.state.step = CallStep::Talking;
            });
        } else {
            way.tell_camera(false).await;
        }
        let mut signs = every(self.room.as_ref().map_or(REPORT_EVERY, |room| room.every));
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
                    Some(Order::Add(people)) if adding.is_none() => adding = self.add(people, way.relay),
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
                    Some(Order::News(CallNews::Partners { people, .. })) => {
                        self.meet(people, us);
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
                added = async { adding.as_mut().expect("it is there").await }, if adding.is_some() => {
                    adding = None;
                    let added = added.unwrap_or(Err(ErrorCode::Internal));
                    let failed = added.is_err();
                    self.change(|active| {
                        if let Some(room) = &mut active.state.room {
                            room.could_not_add = failed;
                        }
                    });
                    self.meet(added.unwrap_or_default(), us);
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
                    faces.advance();
                    if let Some(wanted) = faces.wanted() {
                        way.want(&wanted).await;
                    }
                    for report in sight.reports(lines.sender.source()).into_iter().chain(faces.reports(us)) {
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
                    let shown = self.calls.upgrade();
                    let windows_of = |id: u32| shown.as_ref()?.faces.of(id)?.size();
                    self.change(|active| {
                        active.state.level = active.state.level.saturating_sub(24).max(level);
                        active.state.weak = weak && active.since.is_some();
                        active.state.deaf = deaf;
                        active.state.sight = seen;
                        active.state.own_sight = own_seen;
                        for partner in active.state.room.iter_mut().flat_map(|room| &mut room.others) {
                            partner.sight = windows_of(partner.id);
                        }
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
                    if let Some(studio) = &own.studio {
                        let size = studio.window().size();
                        way.send(relay::picture_report, &own.report()).await;
                        if is_room {
                            way.offer(our_quality(size)).await;
                        }
                    }
                    let (_, sent, _) = lines.sender.sent();
                    log::info!(
                        "call: {sent} packets sent, {} got, {} reports got, {} asked for again, {} of 256 lost, {} ms late, {} pictures, {} whole ones asked for, {} of ours, {} unknown",
                        lines.sounds, lines.reports, lines.again, lines.lost, lines.delay_ms(), sight.pictures + faces.pictures(), sight.wholes_asked, own.pictures, way.unknown
                    );
                }
                _ = signs.tick(), if is_room => self.tell_room(own.studio.is_some(), false),
                _ = acknowledges.tick() => {
                    let them = lines.first_source();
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
                        Received::Media(packet) if is_room && faces.take(&packet) => false,
                        Received::Media(packet) if !is_room && sight.take(&packet) => false,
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
                        Received::Room(there) => {
                            log::info!("call: {} in the room", there.len());
                            self.meet_all(&there, us);
                            faces.keep(|who| there.contains(&who));
                            if let Some(studio) = &own.studio {
                                // Whoever is new has to see something that stands by itself.
                                studio.begin_anew();
                                way.offer(our_quality(studio.window().size())).await;
                            }
                            false
                        }
                        Received::Offers(who, ids) => {
                            faces.offers(who, ids);
                            false
                        }
                        Received::Left(who) if who == us => return Ending::Theirs,
                        Received::Left(who) => {
                            faces.keep(|other| other != who);
                            self.meet(vec![Partner { id: who, takes_part: Some(false), ..Partner::default() }], us);
                            false
                        }
                        Received::Ended => return Ending::Theirs,
                        // Alone in a room nothing else comes. Between two the other side has to be heard.
                        Received::Echo if is_room => false,
                        Received::Echo | Received::Nothing => continue,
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
        if self.room.is_some() {
            return; // Everybody may, at any time.
        }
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

    /// Asks further people into the room.
    fn add(
        &self,
        people: Vec<String>,
        relay: Relay,
    ) -> Option<JoinHandle<Result<Vec<Partner>, ErrorCode>>> {
        let (room, meeting) = self.room.clone().zip(self.meeting.clone())?;
        let (http, session) = (self.http.clone(), self.session.clone());
        Some(tokio::spawn(async move {
            im_chat::add_to_room(&http, &session, &meeting, &room, relay, &people).await
        }))
    }

    /// That we are still there, or also `to_all` whether they can hear us.
    fn tell_room(&self, shows: bool, to_all: bool) {
        let Some((room, meeting)) = self.room.clone().zip(self.meeting.clone()) else {
            return;
        };
        let (http, session) = (self.http.clone(), self.session.clone());
        let state = self.calls.upgrade().and_then(|calls| calls.state());
        let is_silent = state.is_some_and(|state| state.muted || state.deaf);
        tokio::spawn(async move {
            let _ = im_chat::tell_room(&http, &session, &meeting, &room, is_silent, shows, to_all)
                .await;
        });
    }

    fn tell_devices(&self, call: u32, shows: bool) {
        if self.room.is_some() {
            return self.tell_room(shows, true);
        }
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
        let theirs = if self.room.is_some() {
            let calls = self.calls.clone();
            let look = move || calls.upgrade().map_or_else(Vec::new, |calls| calls.tiles());
            Theirs::Group(Box::new(look))
        } else {
            Theirs::One(theirs.clone())
        };
        let recorder = Recorder::start(base, coder, theirs, own, told);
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
    fn new(source: u32, is_room: bool) -> Self {
        let sender = picture::Sender::new(source, u16::from_le_bytes(random()));
        Self {
            studio: None,
            sender: if is_room { sender.for_room() } else { sender },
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
    sender: rtp::Sender,
    /// By their numbers.
    kept: VecDeque<(u16, Vec<u8>)>,
    /// One between two, whatever its number is. In a room one for everybody who has said something.
    voices: Vec<Voice>,
    /// For further voices, only in a room.
    speech: Option<Speech>,
    since: Instant,
    is_weak: bool,
    /// For the log: what has come, what they wanted again, and how much of ours they miss.
    sounds: u32,
    reports: u32,
    again: u32,
    lost: u8,
}

struct Voice {
    decoder: SpeechDecoder,
    queue: Queue,
    received: rtcp::Received,
    heard: Instant,
}

impl Voice {
    fn new(decoder: SpeechDecoder) -> Self {
        Self {
            decoder,
            queue: Queue::default(),
            received: rtcp::Received::default(),
            heard: Instant::now(),
        }
    }

    /// Their next 20 ms.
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
}

impl Lines {
    /// `speech` and `source` are for a room, where everybody is known by the short id in their packets.
    fn new(
        encoder: SpeechEncoder,
        decoder: SpeechDecoder,
        speech: Option<Speech>,
        source: Option<u32>,
    ) -> Self {
        let [a, b, c, d, e, f, g, h, i, j] = random();
        let sender = rtp::Sender::new(
            source.unwrap_or(u32::from_le_bytes([a, b, c, d])),
            u16::from_le_bytes([e, f]),
            u32::from_le_bytes([g, h, i, j]),
        );
        Self {
            encoder,
            sender,
            kept: VecDeque::new(),
            voices: vec![Voice::new(decoder)],
            speech,
            since: Instant::now(),
            is_weak: false,
            sounds: 0,
            reports: 0,
            again: 0,
            lost: 0,
        }
    }

    /// The next 20 ms from the other side, or from everybody together.
    fn next(&mut self) -> [f32; SPEECH_FRAME] {
        let mut mixed = [0.0; SPEECH_FRAME];
        for voice in &mut self.voices {
            for (all, one) in mixed.iter_mut().zip(voice.next()) {
                *all += one;
            }
        }
        if self.voices.len() > 1 {
            mixed.iter_mut().for_each(|all| *all = all.clamp(-1.0, 1.0));
        }
        mixed
    }

    fn first_source(&self) -> u32 {
        self.voices[0].received.source().unwrap_or(0)
    }

    fn delay_ms(&self) -> u32 {
        let delays = self.voices.iter().map(|voice| voice.queue.delay_ms());
        delays.max().unwrap_or(0)
    }

    fn voice_of(&mut self, source: u32) -> usize {
        let Some(speech) = &self.speech else { return 0 };
        let known = |voice: &Voice| voice.received.source().is_none_or(|known| known == source);
        if let Some(n) = self.voices.iter().position(known) {
            return n;
        }
        if self.voices.len() < MOST_VOICES
            && let Ok(decoder) = speech.decoder()
        {
            self.voices.push(Voice::new(decoder));
            return self.voices.len() - 1;
        }
        // Whoever has been silent for the longest time makes room.
        let oldest = self.voices.iter().enumerate();
        let oldest = oldest.min_by_key(|(_, voice)| voice.heard);
        let n = oldest.map_or(0, |(n, _)| n);
        self.voices[n].queue = Queue::default();
        n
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
        let n = self.voice_of(packet.source);
        let voice = &mut self.voices[n];
        voice.heard = Instant::now();
        voice
            .received
            .note(packet.source, packet.sequence, packet.timestamp, now);
        voice.queue.put(packet.sequence, packet.payload.to_vec());
        self.sounds += 1;
        true
    }

    fn report(&mut self) -> Vec<u8> {
        let (first, others) = self.voices.split_first_mut().expect("there is always one");
        let mut report = rtcp::report(&self.sender, &mut first.received, now());
        for voice in others {
            report.extend(rtcp::receipt(
                self.sender.source(),
                &mut voice.received,
                now(),
            ));
        }
        report
    }

    /// Returns the packets that they want again.
    fn hear(&mut self, told: rtcp::Told) -> Vec<Vec<u8>> {
        self.reports += 1;
        self.again += u32::try_from(told.wanted.len()).unwrap_or(0);
        if let Some(sent_at) = told.sent_at {
            // In a room it is not told whose report this is.
            self.voices[0].received.heard(sent_at, now());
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

fn unix_seconds() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default().as_secs()
}

enum Received {
    Media(Vec<u8>),
    Report(Vec<u8>),
    /// Everybody who is in the room.
    Room(Vec<u32>),
    Left(u32),
    /// For everybody.
    Ended,
    /// Somebody tells in which sizes there is a picture of them.
    Offers(u32, Vec<u8>),
    /// The relay is still there.
    Echo,
    /// Something that concerns nobody but the way.
    Nothing,
}

/// The way through a relay that has welcomed us.
struct Way {
    socket: UdpSocket,
    through: Option<SocketAddr>,
    meeting: Meeting,
    we_called: bool,
    is_room: bool,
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
        is_room: bool,
        through: Option<SocketAddr>,
    ) -> Option<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await.ok()?;
        let count = meeting.relays.len();
        let mut way = Self {
            socket,
            through,
            meeting: meeting.clone(),
            we_called,
            is_room,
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
            is_room: self.is_room,
        }
    }

    async fn introduce(&self) {
        let register = relay::register(&self.parties());
        let seconds = unix_seconds();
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
        if self.is_room {
            // The only sign that it is still there while nobody speaks.
            self.send_to(&relay::echo(0, unix_seconds()), self.relay.sound)
                .await;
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
            Some(FromRelay::Room(there)) => Received::Room(there),
            Some(FromRelay::Left(who)) => Received::Left(who),
            Some(FromRelay::Ended) => Received::Ended,
            Some(FromRelay::Offers { who, ids }) => Received::Offers(who, ids),
            Some(FromRelay::Echo { .. }) => Received::Echo,
            Some(_) => Received::Nothing,
            None => {
                self.unknown += 1;
                if self.unknown <= UNKNOWN_LOGGED {
                    let at = |n: usize| self.buffer[..length].get(n).copied().unwrap_or(0);
                    let (kind, command, part) = ([at(0), at(1)], [at(18), at(19)], at(20));
                    log::info!(
                        "call: an unknown packet, {kind:?} {command:?} {part}, {length} bytes"
                    );
                }
                Received::Nothing
            }
        }
    }

    async fn leave(&self) {
        let packet = if self.is_room {
            relay::leave(&self.parties(), self.token)
        } else {
            relay::hang_up(&self.parties())
        };
        self.send_to(&packet, self.relay.sound).await;
    }

    async fn want(&mut self, wanted: &[(u32, u8)]) {
        self.told += 1;
        let packet = relay::want(&self.parties(), self.token, self.told, wanted);
        self.send_to(&packet, self.relay.sound).await;
    }

    async fn offer(&mut self, quality: relay::Quality) {
        self.told += 1;
        let packet = relay::offer(&self.parties(), self.token, self.told, &[quality]);
        self.send_to(&packet, self.relay.sound).await;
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
    fn everybody_in_a_room_is_heard_at_once() {
        let speech = Speech::load().unwrap();
        let lines = |speech: Option<Speech>, of: &Speech| {
            Lines::new(of.encoder().unwrap(), of.decoder().unwrap(), speech, None)
        };
        let loudest = |sources: u32, room: bool| {
            let mut ours = lines(room.then(|| speech.clone()), &speech);
            let mut theirs: Vec<Lines> = (0..sources).map(|_| lines(None, &speech)).collect();
            let mut loudest = 0.0_f32;
            for n in 0..50 {
                let tone = std::array::from_fn(|at| {
                    let at = u16::try_from(n * SPEECH_FRAME + at).unwrap();
                    (f32::from(at) * 0.15).sin() * 0.2
                });
                for one in &mut theirs {
                    assert!(ours.take(&one.pack(&tone)));
                }
                loudest = ours.next().into_iter().fold(loudest, f32::max);
            }
            assert!(!ours.report().is_empty());
            (ours.voices.len(), loudest)
        };
        let (_, one) = loudest(1, true);
        let (voices, three) = loudest(3, true);
        assert!(
            voices == 3 && one > 0.1 && three > 2.0 * one,
            "{one} {three}"
        );
        assert!(three <= 1.0);
        assert_eq!(loudest(20, true).0, MOST_VOICES);
        assert_eq!(loudest(2, false).0, 1);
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
            let (number, _orders) = calls
                .begin(AccountId::random(), "1", true, false, Some(1), None)
                .unwrap();
            calls.change(number, |active| active.state.step = CallStep::Connecting);
            calls.change(number, |active| {
                active.state.step = CallStep::Over(CallEnd::HungUp)
            });
        }
        // Every one of them has had its turn.
        drop(runtime);
        assert_eq!(calls.bell.now(), None);
    }
}
