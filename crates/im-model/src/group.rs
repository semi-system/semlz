/// What someone is in a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Owner,
    Deputy,
    #[default]
    Member,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    pub name: String,
    /// The address of a picture, or empty.
    pub avatar: String,
    pub role: Role,
}

/// What owners and deputies decide for a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupSetting {
    /// Members change neither the name nor the picture.
    NamesLocked,
    /// Messages of the owner and the deputies stand out.
    AdminsMarked,
    /// Members pin nothing.
    PinsLocked,
    /// Who is new reads the latest messages.
    HistoryShared,
    /// Who wants to join has to wait for a yes.
    JoinApproval,
    /// Members write neither notes nor reminders.
    NotesLocked,
    /// Members start no polls.
    PollsLocked,
    /// Members send nothing.
    WritingLocked,
}

impl GroupSetting {
    pub const ALL: [Self; 8] = [
        Self::NamesLocked,
        Self::AdminsMarked,
        Self::PinsLocked,
        Self::HistoryShared,
        Self::JoinApproval,
        Self::NotesLocked,
        Self::PollsLocked,
        Self::WritingLocked,
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupInfo {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub about: String,
    /// The owner, the deputies, and then everyone else.
    pub members: Vec<Member>,
    /// How many there are, also if not all of them are listed.
    pub total: u32,
    /// What we are. Nothing is known about a group that we are not in.
    pub role: Role,
    /// Those that are on.
    pub settings: Vec<GroupSetting>,
    /// With which others can join. Empty if there is none.
    pub link: String,
    /// Those who wait for a yes, if we may give it.
    pub waiting: Vec<Member>,
    /// Those who may not come back, if we manage the group.
    pub blocked: Vec<Member>,
}

impl GroupInfo {
    pub fn has(&self, setting: GroupSetting) -> bool {
        self.settings.contains(&setting)
    }

    /// Whether we decide about settings, the link and new members.
    pub fn is_managed_by_us(&self) -> bool {
        self.role != Role::Member
    }

    pub fn may_rename(&self) -> bool {
        self.is_managed_by_us() || !self.has(GroupSetting::NamesLocked)
    }

    /// Whether we may send them away.
    pub fn may_remove(&self, member: &Member) -> bool {
        match self.role {
            Role::Owner => member.role != Role::Owner,
            Role::Deputy => member.role == Role::Member,
            Role::Member => false,
        }
    }

    pub fn may_write(&self) -> bool {
        self.is_managed_by_us() || !self.has(GroupSetting::WritingLocked)
    }
}

/// Somebody wants us to be in a group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invitation {
    pub group: String,
    pub name: String,
    pub avatar: String,
    /// The name of whoever invites us.
    pub by: String,
    /// We have said yes, and someone there has to agree.
    pub waits: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rights_follow_from_the_role() {
        let someone = |role| Member {
            role,
            ..Member::default()
        };
        let mut group = GroupInfo::default();
        assert!(group.may_rename() && group.may_write() && !group.is_managed_by_us());
        group.settings = vec![GroupSetting::NamesLocked, GroupSetting::WritingLocked];
        assert!(!group.may_rename() && !group.may_write());
        let removes = |group: &GroupInfo| {
            [Role::Owner, Role::Deputy, Role::Member].map(|role| group.may_remove(&someone(role)))
        };
        assert_eq!(removes(&group), [false; 3]);
        group.role = Role::Deputy;
        assert!(group.may_rename() && group.may_write());
        assert_eq!(removes(&group), [false, false, true]);
        group.role = Role::Owner;
        assert_eq!(removes(&group), [false, true, true]);
    }
}
