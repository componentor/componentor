//! What someone may do in an account that they belong to (record 0003, Decision 13). None of these gives any right
//! outside it: Componentor's own staff are in `staff/`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Admin,
    Member,
    Billing,
}

impl Role {
    pub const ALL: [Self; 4] = [Self::Owner, Self::Admin, Self::Member, Self::Billing];

    /// As the table `memberships` has it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
            Self::Billing => "billing",
        }
    }

    /// `None` for a role that this version doesn't know, which may do nothing.
    #[must_use]
    pub fn from_stored(role: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == role)
    }

    /// Reserve a site name, release it and take it back. Every role sees the names.
    #[must_use]
    pub const fn may_change_names(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }

    /// Invite someone with this role, cancel such an invitation, and remove someone who has the role.
    #[must_use]
    pub const fn may_invite_and_remove(self, role: Self) -> bool {
        match self {
            Self::Owner => true,
            Self::Admin => !matches!(role, Self::Owner),
            Self::Member | Self::Billing => false,
        }
    }

    /// Change roles, and what is about the organization itself: its name, whether members need two-factor sign-in, and
    /// whether it's there at all.
    #[must_use]
    pub const fn may_run_it(self) -> bool {
        matches!(self, Self::Owner)
    }
}
