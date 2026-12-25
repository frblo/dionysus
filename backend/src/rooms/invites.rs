use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use uuid::Uuid;

use crate::{
    auth::{AuthError, AuthSession},
    authz::{self, Actor, RoomAction, RoomRole},
    db::Db,
    rooms::{self, routes::RoomDelta},
    state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/invites/{room_id}", get(list_invites))
        .route(
            "/invites/{room_id}/{role}",
            put(reset_invite).delete(disable_invite),
        )
        .route("/join/{token}", get(preview_invite).post(accept_invite))
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Unknown token. Also what a disabled or reset link looks like.
    #[error("invite not found")]
    NotFound,

    #[error("invite links cannot grant ownership")]
    OwnerLink,

    #[error(transparent)]
    Db(#[from] sqlx::Error),

    #[error(transparent)]
    Room(#[from] rooms::Error),

    #[error(transparent)]
    Authz(#[from] authz::Error),

    #[error(transparent)]
    Auth(#[from] AuthError),
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        match self {
            Error::NotFound => StatusCode::NOT_FOUND.into_response(),
            Error::OwnerLink => (StatusCode::BAD_REQUEST, self.to_string()).into_response(),
            Error::Db(e) => {
                tracing::error!(error = ?e, "invite db error");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
            Error::Room(e) => e.into_response(),
            Error::Authz(e) => e.into_response(),
            Error::Auth(e) => e.into_response(),
        }
    }
}

/// An active invite link, as shown to the room's owners.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, export_to = "rooms/invites/RoomInvite.ts"))]
pub struct RoomInvite {
    pub token: Uuid,
    pub role: RoomRole,
}

/// What someone opening an invite link sees before accepting it.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[cfg_attr(test, ts(export, export_to = "rooms/invites/InvitePreview.ts"))]
pub struct InvitePreview {
    pub room_id: Uuid,
    pub room_name: String,
    pub role: RoomRole,
    pub current_role: Option<RoomRole>,
}

/// Postgres storage for invite links.
pub struct InviteRepo<'a> {
    db: &'a Db,
}

impl<'a> InviteRepo<'a> {
    pub fn new(db: &'a Db) -> Self {
        Self { db }
    }

    pub async fn list(&self, room_id: Uuid) -> Result<Vec<RoomInvite>, Error> {
        let rows = sqlx::query!(
            "SELECT token, role FROM room_invites WHERE room_id = $1 ORDER BY role DESC",
            room_id,
        )
        .fetch_all(self.db.pool())
        .await?;

        rows.into_iter()
            .map(|r| {
                parse_role(&r.role).map(|role| RoomInvite {
                    token: r.token,
                    role,
                })
            })
            .collect()
    }

    /// Creates the room's link for `role`, or replaces its token if one
    /// already exists, which invalidates the old link.
    pub async fn reset(&self, room_id: Uuid, role: RoomRole) -> Result<RoomInvite, Error> {
        if role == RoomRole::Owner {
            return Err(Error::OwnerLink);
        }

        let token = sqlx::query_scalar!(
            r#"
            INSERT INTO room_invites (room_id, role)
            VALUES ($1, $2)
            ON CONFLICT (room_id, role) DO UPDATE
            SET token = gen_random_uuid()
            RETURNING token AS "token!"
            "#,
            room_id,
            role.as_str(),
        )
        .fetch_one(self.db.pool())
        .await?;

        Ok(RoomInvite { token, role })
    }

    pub async fn disable(&self, room_id: Uuid, role: RoomRole) -> Result<(), Error> {
        sqlx::query!(
            "DELETE FROM room_invites WHERE room_id = $1 AND role = $2",
            room_id,
            role.as_str(),
        )
        .execute(self.db.pool())
        .await?;

        Ok(())
    }

    /// The room and role a token grants, if the link is still active.
    pub async fn resolve(&self, token: Uuid) -> Result<Option<(Uuid, RoomRole)>, Error> {
        let row = sqlx::query!(
            "SELECT room_id, role FROM room_invites WHERE token = $1",
            token,
        )
        .fetch_optional(self.db.pool())
        .await?;

        row.map(|r| parse_role(&r.role).map(|role| (r.room_id, role)))
            .transpose()
    }
}

fn parse_role(role: &str) -> Result<RoomRole, Error> {
    role.parse()
        .map_err(|e: String| Error::Authz(authz::Error::Backend { source: e.into() }))
}

async fn list_invites(
    AuthSession(session): AuthSession,
    State(state): State<AppState>,
    Path(room_id): Path<Uuid>,
) -> Result<Json<Vec<RoomInvite>>, Error> {
    let actor = Actor::from(&session);
    state
        .authz
        .require_room(&actor, RoomAction::ManageMembers, room_id)
        .await?;

    Ok(Json(InviteRepo::new(&state.db).list(room_id).await?))
}

async fn reset_invite(
    AuthSession(session): AuthSession,
    State(state): State<AppState>,
    Path((room_id, role)): Path<(Uuid, RoomRole)>,
) -> Result<Json<RoomInvite>, Error> {
    let actor = Actor::from(&session);
    state
        .authz
        .require_room(&actor, RoomAction::ManageMembers, room_id)
        .await?;

    Ok(Json(InviteRepo::new(&state.db).reset(room_id, role).await?))
}

async fn disable_invite(
    AuthSession(session): AuthSession,
    State(state): State<AppState>,
    Path((room_id, role)): Path<(Uuid, RoomRole)>,
) -> Result<(), Error> {
    let actor = Actor::from(&session);
    state
        .authz
        .require_room(&actor, RoomAction::ManageMembers, room_id)
        .await?;

    InviteRepo::new(&state.db).disable(room_id, role).await
}

/// Any logged-in user holding the token may see the room's name and the
/// role on offer. Nothing is granted until [`accept_invite`].
async fn preview_invite(
    AuthSession(session): AuthSession,
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
) -> Result<Json<InvitePreview>, Error> {
    let actor = Actor::from(&session);
    let (room_id, role) = InviteRepo::new(&state.db)
        .resolve(token)
        .await?
        .ok_or(Error::NotFound)?;

    let info = state
        .rooms
        .room_info(room_id)
        .await?
        .ok_or(Error::NotFound)?;
    let current_role = state.authz.role_in_room(room_id, &actor).await?;

    Ok(Json(InvitePreview {
        room_id,
        room_name: info.room_name,
        role,
        current_role,
    }))
}

/// Joins the room with the link's role. Only ever raises the caller's role:
/// a member who already has the role, or a higher one, is left unchanged.
/// Returns the room id so the client can navigate to it.
async fn accept_invite(
    AuthSession(session): AuthSession,
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
) -> Result<Json<Uuid>, Error> {
    let actor = Actor::from(&session);
    let (room_id, role) = InviteRepo::new(&state.db)
        .resolve(token)
        .await?
        .ok_or(Error::NotFound)?;

    let current = state.authz.role_in_room(room_id, &actor).await?;
    if current.is_some_and(|current| current.includes(role)) {
        return Ok(Json(room_id));
    }

    state.authz.grant_role(room_id, &actor, role).await?;
    state
        .auth
        .events()
        .room_role_changed(actor.id, room_id, Some(role));

    if let Some(info) = state.rooms.room_info(room_id).await? {
        let _ = state.rooms.gallery_tx.send(RoomDelta::Updated(info));
    }

    Ok(Json(room_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn make_room(pool: &sqlx::PgPool, name: &str) -> Uuid {
        sqlx::query_scalar!(
            "INSERT INTO rooms (room_name) VALUES ($1) RETURNING room_id",
            name
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test]
    async fn reset_creates_then_replaces_the_token(pool: sqlx::PgPool) {
        let room = make_room(&pool, "Act One").await;
        let db = Db::new(pool);
        let repo = InviteRepo::new(&db);

        let first = repo.reset(room, RoomRole::Viewer).await.unwrap();
        let second = repo.reset(room, RoomRole::Viewer).await.unwrap();

        assert_ne!(first.token, second.token);
        assert_eq!(repo.resolve(first.token).await.unwrap(), None);
        assert_eq!(
            repo.resolve(second.token).await.unwrap(),
            Some((room, RoomRole::Viewer))
        );
        assert_eq!(repo.list(room).await.unwrap().len(), 1);
    }

    #[sqlx::test]
    async fn one_link_per_role(pool: sqlx::PgPool) {
        let room = make_room(&pool, "Act One").await;
        let db = Db::new(pool);
        let repo = InviteRepo::new(&db);

        repo.reset(room, RoomRole::Viewer).await.unwrap();
        repo.reset(room, RoomRole::Editor).await.unwrap();

        let roles: Vec<_> = repo
            .list(room)
            .await
            .unwrap()
            .into_iter()
            .map(|i| i.role)
            .collect();
        assert_eq!(roles, vec![RoomRole::Viewer, RoomRole::Editor]);
    }

    #[sqlx::test]
    async fn owner_links_are_rejected(pool: sqlx::PgPool) {
        let room = make_room(&pool, "Act One").await;
        let db = Db::new(pool);

        let result = InviteRepo::new(&db).reset(room, RoomRole::Owner).await;

        assert!(matches!(result, Err(Error::OwnerLink)));
    }

    #[sqlx::test]
    async fn disable_invalidates_the_link(pool: sqlx::PgPool) {
        let room = make_room(&pool, "Act One").await;
        let db = Db::new(pool);
        let repo = InviteRepo::new(&db);

        let invite = repo.reset(room, RoomRole::Editor).await.unwrap();
        repo.disable(room, RoomRole::Editor).await.unwrap();

        assert_eq!(repo.resolve(invite.token).await.unwrap(), None);
    }

    #[sqlx::test]
    async fn deleting_the_room_deletes_its_links(pool: sqlx::PgPool) {
        let room = make_room(&pool, "Act One").await;
        let db = Db::new(pool.clone());
        let repo = InviteRepo::new(&db);

        let invite = repo.reset(room, RoomRole::Viewer).await.unwrap();
        sqlx::query!("DELETE FROM rooms WHERE room_id = $1", room)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(repo.resolve(invite.token).await.unwrap(), None);
    }
}
