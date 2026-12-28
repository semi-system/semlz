#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gender {
    #[default]
    Unknown,
    Male,
    Female,
}

/// Someone's profile, as far as they show it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    /// The one we gave them, or else their own.
    pub name: String,
    pub own_name: String,
    /// The address of a picture, or empty.
    pub avatar: String,
    /// The same one as large as there is, or empty.
    pub large_avatar: String,
    /// What they say about themselves.
    pub about: String,
    /// As the service writes it, such as `01/02/1990`, or empty.
    pub birthday: String,
    pub gender: Gender,
    /// The address of the wide picture behind their own, or empty.
    pub cover: String,
    /// If they show it to us.
    pub phone: String,
    /// The ids of groups that both of us are in.
    pub groups: Vec<String>,
    pub is_friend: bool,
    pub is_blocked: bool,
    /// Not a person but an official account. Nobody becomes its friend, and it has no card to pass on.
    pub is_official: bool,
}

/// Someone who wants to become a friend, or whom we have asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendRequest {
    pub person: Person,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FriendRequests {
    pub received: Vec<FriendRequest>,
    pub sent: Vec<FriendRequest>,
    pub suggested: Vec<Suggestion>,
}

/// Someone whom the service thinks we may know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub person: Person,
    /// The service's `recommSrc` and `recommType`. It wants them back when the suggestion is not wanted.
    pub source: i64,
    pub kind: i64,
}
