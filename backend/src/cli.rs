use std::io::{BufWriter, Write};

use clap::{Parser, Subcommand};
use colored::{ColoredString, Colorize};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    auth::{IdentityError, IdentityStore, UserId},
    authz::{AuthzManager, GlobalRole},
};

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Identity(#[from] IdentityError),

    #[error(transparent)]
    Authz(#[from] crate::authz::Error),

    #[error(transparent)]
    Io(#[from] std::io::Error),

    #[error("invalid user id: {0}")]
    InvalidUserId(#[from] uuid::Error),

    #[error("user not found: {0}")]
    UserNotFound(UserId),

    #[error("invalid role {0:?}; expected one of: admin, user, guest")]
    InvalidRole(String),

    #[error(
        "global roles are managed externally (e.g. by Hive) and cannot be changed from the CLI"
    )]
    RoleManagementDisabled,
}

/// CLI parser managed via [`clap`].
#[derive(Debug, Parser)]
#[command(name = "dionysus", version, about = "Dionysus server CLI")]
pub struct Cli {
    #[command(subcommand)]
    command: Option<CliCommand>,
}

#[derive(Debug, Subcommand)]
pub enum CliCommand {
    /// List all users currently registered in the database.
    #[command(alias = "list_users")]
    ListUsers,

    /// List all users currently in the database which have the admin role.
    #[command(alias = "list_admins")]
    ListAdmins,

    /// Grant a (pre-existing) user a certain role. This ignores their previous role.
    /// Only works with global roles not managed with hive.
    #[command(alias = "set_role")]
    SetRole {
        #[arg(value_name = "USER_ID")]
        user_id: String,

        #[arg(value_name = "ROLE")]
        role: String,
    },
}

impl Cli {
    /// Checks if any of the CLI commands have been called.
    pub fn some(&self) -> bool {
        self.command.is_some()
    }
}

/// The engine behind the [`Cli`], which manages the underlying operations.
///
/// Note that CLI commands run in a separate process from any running server.
pub struct CliEngine {
    cli: Cli,
    identity: IdentityStore,
    authz: AuthzManager,
}

impl CliEngine {
    pub fn new(cli: Cli, identity: IdentityStore, authz: AuthzManager) -> Self {
        CliEngine {
            cli,
            identity,
            authz,
        }
    }

    /// Runs the [`CliEngine`] command which has been passed. Assumes that two commands cannot be
    /// passed at the same time.
    pub async fn run(self) -> Result<(), Error> {
        let mut output = BufWriter::new(std::io::stdout());
        self.run_with_writer(&mut output).await?;
        output.flush()?;
        Ok(())
    }

    /// Same as [`Self::run`], but writes command output to the given writer.
    async fn run_with_writer<W: Write>(self, output: &mut W) -> Result<(), Error> {
        match &self.cli.command {
            Some(CliCommand::ListUsers) => self.list_users(output).await?,
            Some(CliCommand::ListAdmins) => self.list_admins(output).await?,
            Some(CliCommand::SetRole { user_id, role }) => {
                self.set_role(user_id, role, output).await?
            }
            None => unreachable!(),
        }

        Ok(())
    }

    async fn list_users<W: Write>(&self, output: &mut W) -> Result<(), Error> {
        let users = self.identity.list_users().await?;
        writeln!(
            output,
            "Listing users with their roles, separated by newlines. \
            Global roles are denoted as Admin ({}), User ({}) and Guest ({}).\n\
            DISPLAY_NAME (GLOBAL_ROLE) USER_ID EMAIL",
            global_role_to_colored_string(&GlobalRole::Admin),
            global_role_to_colored_string(&GlobalRole::User),
            global_role_to_colored_string(&GlobalRole::Guest),
        )?;

        for u in users {
            let role = self.authz.global_role(&u.id.into()).await?;
            writeln!(
                output,
                "{} ({}) {} {}",
                u.display_name,
                global_role_to_colored_string(&role),
                u.id,
                u.email.as_deref().unwrap_or("-"),
            )?;
        }

        Ok(())
    }

    async fn list_admins<W: Write>(&self, output: &mut W) -> Result<(), Error> {
        let users = self.identity.list_users().await?;
        writeln!(
            output,
            "Listing all users with the admin role, separated by newlines.\n\
            DISPLAY_NAME USER_ID",
        )?;

        for u in users {
            let role = self.authz.global_role(&u.id.into()).await?;
            if role == GlobalRole::Admin {
                writeln!(output, "{} {}", u.display_name, u.id)?;
            }
        }

        Ok(())
    }

    /// Grant a registered user a global role. This does not affect roles managed by `hive`.
    ///
    /// Like all CLI commands, this runs out-of-process and does not emit a
    /// [`UserEvent`](crate::auth::UserEvent) to any running server.
    async fn set_role<W: Write>(
        &self,
        id_str: &str,
        role_str: &str,
        output: &mut W,
    ) -> Result<(), Error> {
        let id = Uuid::parse_str(id_str)?;
        let role: GlobalRole = role_str
            .to_lowercase()
            .parse()
            .map_err(|_| Error::InvalidRole(role_str.to_string()))?;

        if !self.authz.role_management_enabled() {
            return Err(Error::RoleManagementDisabled);
        }

        let user_id = UserId::from(id);
        if self.identity.get_user(user_id).await?.is_none() {
            return Err(Error::UserNotFound(user_id));
        }

        self.authz.set_global_role(&user_id.into(), role).await?;

        writeln!(
            output,
            "Successfully set user {} to {}.",
            id,
            global_role_to_colored_string(&role)
        )?;

        Ok(())
    }
}

fn global_role_to_colored_string(role: &GlobalRole) -> ColoredString {
    let rs = global_role_to_string(role);
    match role {
        GlobalRole::Guest => rs.blue(),
        GlobalRole::User => rs.green(),
        GlobalRole::Admin => rs.red(),
    }
}

fn global_role_to_string(role: &GlobalRole) -> &'static str {
    match role {
        GlobalRole::Guest => "G",
        GlobalRole::User => "U",
        GlobalRole::Admin => "A",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use clap::Parser;
    use uuid::Uuid;

    use super::{Cli, CliCommand, CliEngine, Error};
    use crate::{
        auth::IdentityStore,
        authz::{Actor, AuthzManager, GlobalRole, PgAuthz},
        db::Db,
    };

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("dionysus").chain(args.iter().copied())).unwrap()
    }

    fn pg_authz(db: Db) -> AuthzManager {
        let pg_authz = Arc::new(PgAuthz::new(db));
        AuthzManager::new(pg_authz.clone(), Some(pg_authz.clone()), pg_authz)
    }

    #[test]
    fn rejects_multiple_commands() {
        assert!(Cli::try_parse_from(["dionysus", "list-users", "list-admins"]).is_err());
    }

    #[test]
    fn no_command_means_server_mode() {
        assert!(!parse(&[]).some());
    }

    #[test]
    fn parses_set_role_arguments() {
        let id = Uuid::new_v4();
        let cli = parse(&["set-role", &id.to_string(), "admin"]);

        assert!(cli.some());
        assert!(matches!(
            &cli.command,
            Some(CliCommand::SetRole { user_id, role })
                if user_id == &id.to_string() && role == "admin"
        ));
    }

    #[test]
    fn accepts_underscore_aliases() {
        let cli = parse(&["list_users"]);

        assert!(matches!(cli.command, Some(CliCommand::ListUsers)));
        assert!(cli.some());
    }

    #[sqlx::test]
    async fn set_role_updates_an_existing_user(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let authz = pg_authz(db);
        let (id, _) = identity
            .resolve_or_create("google", "subject", "Ada", None)
            .await
            .unwrap();

        let cli = parse(&["set-role", &id.0.to_string(), "admin"]);
        let mut output = Vec::new();
        CliEngine::new(cli, identity, authz.clone())
            .run_with_writer(&mut output)
            .await
            .unwrap();

        assert_eq!(
            authz.global_role(&Actor::from(id)).await.unwrap(),
            GlobalRole::Admin
        );
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains(&format!("Successfully set user {id}")));
    }

    #[sqlx::test]
    async fn set_role_reports_an_unknown_user(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let authz = pg_authz(db);
        let id = Uuid::new_v4();

        let cli = parse(&["set-role", &id.to_string(), "admin"]);
        let mut output = Vec::new();
        let err = CliEngine::new(cli, identity, authz)
            .run_with_writer(&mut output)
            .await
            .unwrap_err();

        assert!(matches!(err, Error::UserNotFound(found) if found.0 == id));
        assert!(output.is_empty());
    }

    #[sqlx::test]
    async fn set_role_rejects_an_invalid_role(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let authz = pg_authz(db);
        let (id, _) = identity
            .resolve_or_create("google", "subject", "Ada", None)
            .await
            .unwrap();

        let cli = parse(&["set-role", &id.0.to_string(), "owner"]);
        let mut output = Vec::new();
        let err = CliEngine::new(cli, identity, authz)
            .run_with_writer(&mut output)
            .await
            .unwrap_err();

        assert!(matches!(err, Error::InvalidRole(role) if role == "owner"));
        assert!(output.is_empty());
    }

    #[sqlx::test]
    async fn set_role_fails_when_role_management_is_disabled(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let pg_authz = Arc::new(PgAuthz::new(db));
        let authz = AuthzManager::new(pg_authz.clone(), None, pg_authz);
        let (id, _) = identity
            .resolve_or_create("google", "subject", "Ada", None)
            .await
            .unwrap();

        let cli = parse(&["set-role", &id.0.to_string(), "admin"]);
        let mut output = Vec::new();
        let err = CliEngine::new(cli, identity, authz)
            .run_with_writer(&mut output)
            .await
            .unwrap_err();

        assert!(matches!(err, Error::RoleManagementDisabled));
        assert!(output.is_empty());
    }

    #[sqlx::test]
    async fn list_users_includes_roles_ids_and_emails(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let authz = pg_authz(db);
        let (ada, _) = identity
            .resolve_or_create("google", "ada", "Ada", Some("ada@example.com"))
            .await
            .unwrap();
        let (bob, _) = identity
            .resolve_or_create("google", "bob", "Bob", None)
            .await
            .unwrap();
        authz
            .set_global_role(&Actor::from(ada), GlobalRole::Admin)
            .await
            .unwrap();

        let cli = parse(&["list-users"]);
        let mut output = Vec::new();
        CliEngine::new(cli, identity, authz)
            .run_with_writer(&mut output)
            .await
            .unwrap();

        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("DISPLAY_NAME (GLOBAL_ROLE) USER_ID EMAIL"));
        assert!(output.contains("ada@example.com"));
        assert!(output.contains(&ada.to_string()));
        assert!(output.contains(&bob.to_string()));
        assert!(
            output
                .lines()
                .any(|line| line.starts_with("Bob (") && line.ends_with(&format!("{bob} -")))
        );
    }

    #[sqlx::test]
    async fn list_admins_only_lists_admins(pool: sqlx::PgPool) {
        let db = Db::new(pool);
        let identity = IdentityStore::new(db.clone());
        let authz = pg_authz(db);
        let (admin, _) = identity
            .resolve_or_create("google", "admin", "Ada", None)
            .await
            .unwrap();
        let (guest, _) = identity
            .resolve_or_create("google", "guest", "Bob", None)
            .await
            .unwrap();
        authz
            .set_global_role(&Actor::from(admin), GlobalRole::Admin)
            .await
            .unwrap();

        let cli = parse(&["list-admins"]);
        let mut output = Vec::new();
        CliEngine::new(cli, identity, authz)
            .run_with_writer(&mut output)
            .await
            .unwrap();

        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("Ada"));
        assert!(output.contains(&admin.to_string()));
        assert!(!output.contains("Bob"));
        assert!(!output.contains(&guest.to_string()));
    }
}
