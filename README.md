# Dionysus

A web application for collaboratively writing screenplays in the [Fountain](https://fountain.io/syntax/) markup language. Allows for collaborative real time editing on screenplays, and exporting them to multiple formats (such as HTML and PDF).

## Running

The recommended way to run Dionysus locally (e.g. during development) is via the compose file.

```sh
podman-compose --file compose.yml up
```

This starts the application, a local `PostgreSQL` instance, and a mock OIDC provider with sensible development defaults.

For production deployments, use the published Docker image and configure it as described in the [Configuration](#configuration) section. Mount a configuration file to `/etc/dionysus/config.toml` or set `DIONYSUS_` environment variables as needed.

### Server CLI

Dionysus has a rudimentary server CLI for emergency use. The image entrypoint is the server binary, so CLI subcommands can be passed directly. While the server container is running:

```sh
docker compose exec dionysus dionysus list-users
```

For a one-off container with the same configuration and network:

```sh
docker compose run --rm dionysus list-users
```

The CLI only requires `database.url` (and `hive.*` if configured). With plain `docker run`, pass the same config/environment and database network, then the CLI subcommand. Pass the `-h` or `--help` flag for information about the available commands.

## Development

### Local test users

The mock OIDC provider's login form only creates a bare subject. To tests flows which need more information (verified email, name, etc.) you can seed users before running:

```sh
./scripts/seed_dev_user.py alice@example.com
```

Then log in with that subject. See `--help` for more details on how to use the script.

### Testing with Hive

An opt-in compose override runs a local Hive next to Dionysus, using the same mock OIDC provider.

```sh
docker compose -f compose.yml -f compose.hive.yml up -d
```

Hive requires a `name` claim, which the mock's login form doesn't provide, so register your test users first (here `alice` is just an example):

```sh
./scripts/seed_dev_user.py alice --name Alice --email alice@example.com
```

Set up Hive at <http://localhost:6869>:
1. Log in through the `mock-oidc` as one of the seeded users, e.g. `alice`. The first user to log in becomes a Hive administrator.
2. Follow the setup steps in [Hive config](#hive-config). Add your test users to the groups created.
3. Copy the token secret (not its id) and recreate Dionysus with it:

```sh
HIVE_TOKEN=<secret> docker compose -f compose.yml -f compose.hive.yml up -d dionysus
```

Then log in to Dionysus at <http://localhost:8000> with the provider `dev` and one of your test users. Roles refresh every 5 seconds.

> [!NOTE]
> Hive's usernames must match `^[a-z0-9]{2,}$`, so only specify those as the subject in `mock-oidc`.

## Configuration

### General

| Setting | Required | Format |
| --- | --- | --- |
| database.url | Yes | postgresql://USER:PWD@HOST:PORT/DB |
| oidc.external_base_url | Yes | Base for externally reachable url. E.g. "https://your-domain.com" |
| `oidc.providers.<name>` | Yes | See [OIDC provider config](#oidc-providers-config) section |
| hive.* | No | Take roles from Hive. See [Hive config](#hive-config) section |
| logging.filter | No | [`tracing_subscriber` env-filter](https://docs.rs/tracing-subscriber/0.3.23/tracing_subscriber/filter/struct.EnvFilter.html) directive. Default: "info" |
| logging.json | No | Emit logs as JSON. Default: true |
| listener.ip | No | Default: 0.0.0.0 (listen everywhere) |
| listener.port | No | Default: 8000 |

These settings can be configured either through a `TOML` file or `DIONYSUS_` environment variables.

The default configuration file location is `/etc/dionysus/config.toml`. To use a different path, set `DIONYSUS_CONFIG` environment variable to desired path.
When using the Docker image, mount your configuration file to `/etc/dionysus/config.toml` (recommended read only).

Example (Compose):
```yaml
services:
    dionysus:
        image: ghcr.io/frblo/dionysus:latest
        volumes:
            - ./dionysus.toml:/etc/dionysus/config.toml:ro
```

Environment variables are prefixed with `DIONYSUS_`. They use uppercase names and replace dots (`.`) with double underscores (`__`) to represent nested configuration keys (e.g. `DIONYSUS_DATABASE__URL`).

Environment variables override values from the configuration file.

For secrets, it is generally recommended to use environment variables rather than storing them in a file.

### OIDC providers config
Dionysus supports having multiple OIDC providers at the same time. Each one of these needs the following information.

| Setting | Required | Format |
| --- | --- | --- |
| `oidc.providers.<name>.issuer` | Yes | Base url of the issuer |
| `oidc.providers.<name>.external_issuer` | No | An external url to the issuer reachable from the browser |
| `oidc.providers.<name>.client_id` | Yes | Client id for issuer |
| `oidc.providers.<name>.client_secret` | Yes | Client secret for issuer |
| `oidc.providers.<name>.scopes` | Yes | A list of the scopes to request from the issuer |

These are configured in the same way as described above where `<name>` specifies the identifier for the issuer.

```toml
[oidc.providers.your_oidc]
issuer = "https://your-oidc-domain"
client_id = "oidc-client"
client_secret = "oidc-secret" # Should preferably be stored in an environment variable
scopes = ["openid", "profile", "email"]
```
or the same using environment variables

```sh
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__ISSUER="https://your-oidc-domain"
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__CLIENT_ID="oidc-client"
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__CLIENT_SECRET="oidc-secret"
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__SCOPES__0="openid"
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__SCOPES__1="profile"
DIONYSUS_OIDC__PROVIDERS__YOUR_OIDC__SCOPES__2="email"
```

### Hive config

Optional. When set, global roles come from [Hive](https://github.com/datasektionen/hive) instead of the local database.

| Setting | Required | Format |
| --- | --- | --- |
| hive.base_url | Yes | Base url of Hive |
| hive.token | Yes | API secret token for the Hive system `dionysus` |
| hive.provider_id | Yes | Name of the OIDC provider (`oidc.providers.<name>`) that logs in against Hive's identity provider |
| hive.cache_ttl_secs | No | Default: 60 |
| hive.timeout_secs | No | Default: 5 |

Setup in Hive:
1. Create a system `dionysus`.
2. Add the unscoped permissions `admin` and `user` to it.
3. Assign them to the groups that should have them (Create groups if needed).
4. Create an API token for the system and save the token secret.
5. Give the newly created API the permission `$hive:api-check-permissions` (Done from the Hive system panel).

Users are matched by their subject at `hive.provider_id`, so they need to have logged in with that provider. Everyone else is a guest. Roles are only changeable in Hive, and take effect in Dionysus within `hive.cache_ttl_secs`. If Hive can't be reached role lookups fail and Dionysus will not work properly.

## Issues

Please make issues on this repository if you experience problems with the application. Please direct any issues concerning the screenplay exporting to the [Rustwell](https://github.com/frblo/rustwell/issues) repository instead, as that is the engine handling the exports.
