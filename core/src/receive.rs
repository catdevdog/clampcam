//! 연결한 폰에서 영상을 받음. 케이블을 꽂거나 뽑아도 다른 길로 이어서 받음.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::link::{CableWatch, Link, Links};
use crate::message::{Battery, Command, Set, Start, State};
use crate::session::{CloseReason, Sender, Session, SessionEvent};
use crate::trouble::Trouble;

pub enum Event<'a> {
    /// 연결됐거나 다른 길로 넘어감.
    Linked(&'a Link),
    State(&'a State),
    /// 연결한 직후와 바뀔 때. 예전 폰 앱은 보내지 않음.
    Battery(Battery),
    /// H.264. SPS와 PPS이거나 한 프레임.
    Data { bytes: &'a [u8], kind: Data },
    /// 1초마다.
    Tick(&'a Session),
    /// 끊겨서 다른 길을 찾는 중.
    Lost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Data {
    Config,
    Keyframe,
    Frame,
}

/// 송출이 정상으로 끝난 까닭.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// 받는 쪽이 그만둠.
    Done,
    Phone,
    /// 사용자가 폰에서 송출을 중지함.
    Stopped,
}

/// 다른 스레드에서 폰을 조작하는 손잡이. 연결이 바뀌어도 그대로 씀.
#[derive(Clone)]
pub struct Remote(Arc<Mutex<Wanted>>);

struct Wanted {
    start: Start,
    sender: Option<Sender>,
}

impl Remote {
    /// `start.lens`가 비어 있으면 첫 번째 렌즈.
    pub fn new(start: Start) -> Remote {
        Remote(Arc::new(Mutex::new(Wanted { start, sender: None })))
    }

    pub fn wanted(&self) -> Start {
        self.0.lock().unwrap().start.clone()
    }

    /// 렌즈나 화질을 바꿈. 받는 중이면 폰이 새 설정으로 다시 시작함.
    pub fn change(&self, edit: impl FnOnce(&mut Start)) {
        let sender = {
            let mut wanted = self.0.lock().unwrap();
            let before = wanted.start.clone();
            edit(&mut wanted.start);
            if wanted.start == before {
                return;
            }
            wanted.sender.clone().map(|s| (s, wanted.start.clone()))
        };
        if let Some((sender, start)) = sender {
            // 실패하면 받는 쪽에서 곧 끊긴 것을 알게 됨.
            let _ = sender.send(&Command::Start(start));
        }
    }

    pub fn set(&self, change: Set) {
        self.send(&Command::Set(change));
    }

    pub fn request_keyframe(&self) {
        self.send(&Command::Keyframe);
    }

    fn send(&self, command: &Command) {
        // 쓰기가 막혀도 다른 조작까지 막지 않게 잠금을 먼저 풂.
        let sender = self.0.lock().unwrap().sender.clone();
        if let Some(sender) = sender {
            let _ = sender.send(command);
        }
    }

    fn start_on(&self, session: &Session) -> Result<(), Trouble> {
        let lenses = &session.phone.lenses;
        let start = {
            let mut wanted = self.0.lock().unwrap();
            let id = &wanted.start.lens;
            let lens = if id.is_empty() { lenses.first() } else { lenses.iter().find(|l| l.id == *id) };
            let lens = lens.ok_or_else(|| Trouble::NoLens { ids: lenses.iter().map(|l| l.id.clone()).collect() })?;
            wanted.start.lens = lens.id.clone();
            wanted.sender = Some(session.sender());
            wanted.start.clone()
        };
        Ok(session.send(&Command::Start(start))?)
    }

    fn end(&self) {
        self.0.lock().unwrap().sender = None;
    }
}

/// 송출을 시작하고 받은 것을 `sink`에 넘김. `sink`가 `false`를 돌려주면 끝냄.
pub fn receive<E: From<Trouble>>(
    links: &Links,
    link: Link,
    remote: &Remote,
    mut sink: impl FnMut(Event) -> Result<bool, E>,
) -> Result<End, E> {
    let result = run(links, link, remote, &mut sink);
    remote.end();
    result
}

fn run<E: From<Trouble>>(
    links: &Links,
    mut link: Link,
    remote: &Remote,
    sink: &mut impl FnMut(Event) -> Result<bool, E>,
) -> Result<End, E> {
    sink(Event::Linked(&link))?;
    remote.start_on(&link.session)?;
    let mut cable = links.watch_cable(&link);
    let mut next: Option<Link> = None;
    let mut tick = Instant::now();
    loop {
        if let (None, Some(found)) = (&next, cable.as_ref().and_then(CableWatch::take)) {
            // 폰은 새 연결이 시작을 요청하면 그쪽으로만 영상을 보냄.
            next = remote.start_on(&found.session).is_ok().then_some(found);
        }
        let mut go_on = true;
        if let Some(found) = next.take() {
            match found.session.next(Duration::from_millis(2)) {
                Some(SessionEvent::VideoConfig(config)) => {
                    link = found;
                    cable = None;
                    sink(Event::Linked(&link))?;
                    go_on = sink(Event::Data { bytes: &config, kind: Data::Config })?;
                }
                Some(SessionEvent::Closed(_)) => {
                    // 넘어가지 못했으므로 쓰던 연결로 다시 받음.
                    remote.start_on(&link.session)?;
                    cable = links.watch_cable(&link);
                }
                Some(SessionEvent::Battery(b)) => {
                    next = Some(found);
                    go_on = sink(Event::Battery(b))?;
                }
                _ => next = Some(found),
            }
        }
        let wait = Duration::from_millis(if next.is_some() { 5 } else { 200 });
        go_on &= match link.session.next(wait) {
            Some(SessionEvent::Video(v)) => {
                let kind = if v.keyframe { Data::Keyframe } else { Data::Frame };
                sink(Event::Data { bytes: &v.data, kind })?
            }
            Some(SessionEvent::VideoConfig(c)) => sink(Event::Data { bytes: &c, kind: Data::Config })?,
            Some(SessionEvent::Battery(b)) => sink(Event::Battery(b))?,
            Some(SessionEvent::State(s)) => match (s.streaming, &s.reason) {
                (true, _) => {
                    // 폰에서 렌즈를 바꿨으면 다시 연결할 때도 그 렌즈를 씀.
                    remote.0.lock().unwrap().start.lens = s.lens.clone();
                    sink(Event::State(&s))?
                }
                (false, Some(r)) if r == "stopped_on_phone" => return Ok(End::Stopped),
                (false, Some(r)) => return Err(Trouble::Camera(r.clone()).into()),
                (false, None) => true,
            },
            Some(SessionEvent::Closed(why)) => {
                go_on &= sink(Event::Lost)?;
                // 이미 시작을 요청해 둔 연결이 있으면 그대로 씀.
                let other = match next.take() {
                    Some(found) => Some(found),
                    None => links.reopen(&link).filter(|l| remote.start_on(&l.session).is_ok()),
                };
                match (other, why) {
                    (Some(other), _) => {
                        link = other;
                        cable = links.watch_cable(&link);
                        sink(Event::Linked(&link))?
                    }
                    (None, CloseReason::Local | CloseReason::Phone) => return Ok(End::Phone),
                    (None, CloseReason::Lost(why)) => return Err(Trouble::Lost(why).into()),
                    (None, CloseReason::PhoneError(e)) => return Err(Trouble::Lost(e.message).into()),
                }
            }
            None => true,
        };
        if tick.elapsed() >= Duration::from_secs(1) {
            tick = Instant::now();
            go_on &= sink(Event::Tick(&link.session))?;
        }
        if !go_on {
            let _ = link.session.send(&Command::Stop);
            return Ok(End::Done);
        }
    }
}
