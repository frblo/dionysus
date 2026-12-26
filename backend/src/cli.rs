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

    #[error("invalid role passed to CLI")]
    InvalidRole,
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
    pub async fn run(mut self) -> Result<(), Error> {
        if self.cli.list_users {
            self.list_users().await?;
        } else if self.cli.list_admins {
            self.list_admins().await?;
        } else if self.cli.set_role.is_some() {
            self.set_role().await?;
        } else {
            unreachable!();
        }

        Ok(())
    }

    async fn list_users(&self) -> Result<(), Error> {
        let mut output = BufWriter::new(std::io::stdout());

        let users = self.identity.list_users().await?;
        writeln!(
            &mut output,
            "Listing users with their roles, separated by newlines. \
            Global roles are denoted as Admin ({}), User ({}) and Guest ({}).\n\
            DISPLAY_NAME (GLOBAL_ROLE) USER_ID",
            global_role_to_colored_string(&GlobalRole::Admin),
            global_role_to_colored_string(&GlobalRole::User),
            global_role_to_colored_string(&GlobalRole::Guest),
        )?;

        for u in users {
            let role = self.authz.global_role(&u.id.into()).await?;
            writeln!(
                &mut output,
                "{} ({}) {}",
                u.display_name,
                global_role_to_colored_string(&role),
                u.id,
            )?;
        }

        Ok(())
    }

    async fn list_admins(&self) -> Result<(), Error> {
        let mut output = BufWriter::new(std::io::stdout());

        let users = self.identity.list_users().await?;
        writeln!(
            &mut output,
            "Listing all users with the admin role, separated by newlines.\n\
            DISPLAY_NAME USER_ID",
        )?;

        for u in users {
            let role = self.authz.global_role(&u.id.into()).await?;
            if role == GlobalRole::Admin {
                writeln!(&mut output, "{} {}", u.display_name, u.id)?;
            }
        }

        Ok(())
    }

    /// Grant a registered user a global role. This does not affect roles managed by `hive`.
    async fn set_role(&mut self) -> Result<(), Error> {
        let mut output = BufWriter::new(std::io::stdout());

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

        let role = match role_str.to_lowercase().as_str() {
            "admin" => GlobalRole::Admin,
            "user" => GlobalRole::User,
            "guest" => GlobalRole::Guest,
            _ => return Err(Error::InvalidRole),
        };

        self.authz
            .set_global_role(&UserId::from(id).into(), role)
            .await?;

        writeln!(
            &mut output,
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
