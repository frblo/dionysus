use tokio::sync::broadcast;
use uuid::Uuid;

use crate::auth::UserId;
use crate::authz::{GlobalRole, RoomRole};

/// Something about a user changed that their open sessions should react to.
#[derive(Debug, Clone)]
pub enum UserEvent {
    RoleChanged {
        user_id: UserId,
        role: GlobalRole,
    },
    DisplayNameChanged {
        user_id: UserId,
        display_name: String,
    },
    RoomRoleChanged {
        user_id: UserId,
        room_id: Uuid,
        role: Option<RoomRole>,
    },
}

/// Broadcasts [`UserEvent`]s, carrying the new value so the frontend can
/// patch its state instead of re-fetching it.
#[derive(Clone)]
pub struct UserEvents {
    tx: broadcast::Sender<UserEvent>,
}

impl UserEvents {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(16);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<UserEvent> {
        self.tx.subscribe()
    }

    pub fn role_changed(&self, user_id: UserId, role: GlobalRole) {
        let _ = self.tx.send(UserEvent::RoleChanged { user_id, role });
    }

    pub fn display_name_changed(&self, user_id: UserId, display_name: &str) {
        let _ = self.tx.send(UserEvent::DisplayNameChanged {
            user_id,
            display_name: display_name.to_string(),
        });
    }

    /// `role` [`None`] signals that the role was removed.
    pub fn room_role_changed(&self, user_id: UserId, room_id: Uuid, role: Option<RoomRole>) {
        let _ = self.tx.send(UserEvent::RoomRoleChanged {
            user_id,
            room_id,
            role,
        });
    }
}
