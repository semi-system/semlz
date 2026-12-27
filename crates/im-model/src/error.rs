/// Why a command failed. The numbers cross the language boundary; 0 is reserved for success.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ErrorCode {
    Internal = 1,
    Network = 2,
    Timeout = 3,
    SessionExpired = 4,
    RateLimited = 5,
    Rejected = 6,
    NotFound = 7,
    /// Someone other than expected scanned the code.
    WrongAccount = 8,
    /// Files or a key on this machine cannot be opened. Nothing was changed.
    Unavailable = 9,
    /// It was done for some of the people, but not for all.
    Partly = 10,
    /// Someone else has to agree first.
    Waiting = 11,
}
