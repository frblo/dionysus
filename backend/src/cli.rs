use std::io::{BufWriter, Write};

use clap::{ArgGroup, Parser};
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
#[command(name = "dionysus", version, about = "Dionysus server CLI", group(
    ArgGroup::new("mode")
        .args(["list_users", "list_admins", "set_role"])
        .multiple(false) // errors if >1 are passed
        .required(false)
))]
pub struct Cli {
    /// List all users currently registered in the database.
    #[arg(long, default_value_t = false)]
    list_users: bool,

    /// List all users currently in the database which have the admin role.
    #[arg(long, default_value_t = false)]
    list_admins: bool,

    /// Grant a (pre-existing) user a certain role. This ignores their previous role.
    /// Only works with global roles not managed with hive.
    #[arg(long, num_args = 2, value_names = ["USER_ID", "ROLE"])]
    set_role: Option<Vec<String>>,
}

impl Cli {
    /// Checks if any of the CLI commands have been called.
    pub fn some(&self) -> bool {
        self.list_users || self.list_admins || self.set_role.is_some()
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
    async fn run_with_writer<W: Write>(mut self, output: &mut W) -> Result<(), Error> {
        if self.cli.list_users {
            self.list_users(output).await?;
        } else if self.cli.list_admins {
            self.list_admins(output).await?;
        } else if self.cli.set_role.is_some() {
            self.set_role(output).await?;
        } else {
            unreachable!();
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
    async fn set_role<W: Write>(&mut self, output: &mut W) -> Result<(), Error> {
        let args = self
            .cli
            .set_role
            .as_mut()
            .expect("set_role was called without correct arguments");
        let role_str = args
            .pop()
            .expect("set_role input vec should contain two arguments");
        let id_str = args
            .pop()
            .expect("set_role input vec should contain two arguments");

        let id = Uuid::parse_str(&id_str)?;
        let role: GlobalRole = role_str
            .to_lowercase()
            .parse()
            .map_err(|_| Error::InvalidRole(role_str))?;

        if !self.authz.role_management_enabled() {
            return Err(Error::RoleManagementDisabled);
        }

        let user_id = id.into();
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
