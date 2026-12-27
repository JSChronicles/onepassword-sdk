use crate::{Client, ClientConfig, Error};
use std::{env, fmt, time::Duration};
use zeroize::Zeroizing;

/// Configured API clients. Credentials stay bound to their respective hosts.
#[derive(Clone)]
pub struct OnePassword {
    connect: Option<Client>,
    #[cfg(feature = "service-account")]
    service: Option<crate::ServiceAccount>,
    #[cfg(feature = "embedded")]
    embedded: Option<crate::embedded::Account>,
    #[cfg(any(feature = "users", feature = "events"))]
    admin: Option<crate::AdminClient>,
    #[cfg(feature = "partnership")]
    billing: Option<crate::partnership::PartnershipClient>,
}

#[cfg(any(feature = "users", feature = "events"))]
enum Credentials {
    Token(Zeroizing<String>),
    Application(String, Zeroizing<String>),
}

/// Configure only the APIs your application uses.
#[derive(Default)]
pub struct Builder {
    config: ClientConfig,
    #[cfg(any(feature = "embedded", feature = "service-account"))]
    service: Option<Zeroizing<String>>,
    #[cfg(feature = "service-account")]
    op_path: Option<std::path::PathBuf>,
    connect: Option<(String, Zeroizing<String>)>,
    #[cfg(any(feature = "users", feature = "events"))]
    admin: Option<(String, String, Credentials)>,
    #[cfg(feature = "partnership")]
    billing: Option<(String, Zeroizing<String>)>,
}
redacted_debug!(Builder, OnePassword);

impl OnePassword {
    /// Start without reading the environment.
    pub fn builder() -> Builder {
        Builder::default()
    }
    /// Configure enabled APIs from the environment.
    pub fn from_env() -> Result<Self, Error> {
        Self::builder().from_env()?.build()
    }
    #[cfg(feature = "service-account")]
    /// Use the 1Password CLI with a service account.
    pub fn service_account(&self) -> Result<&crate::ServiceAccount, Error> {
        self.service
            .as_ref()
            .ok_or(Error::Unconfigured("Service Account"))
    }
    #[cfg(feature = "embedded")]
    /// Access the in-process service account.
    pub fn account(&self) -> Result<&crate::embedded::Account, Error> {
        self.embedded
            .as_ref()
            .ok_or(Error::Unconfigured("embedded service account"))
    }
    /// Connect vault and secret operations.
    pub fn connect(&self) -> Result<&Client, Error> {
        self.connect.as_ref().ok_or(Error::Unconfigured("Connect"))
    }
    #[cfg(any(feature = "users", feature = "events"))]
    /// Regional Users and Events operations.
    pub fn admin(&self) -> Result<&crate::AdminClient, Error> {
        self.admin.as_ref().ok_or(Error::Unconfigured("Admin"))
    }
    #[cfg(feature = "partnership")]
    /// Partner billing operations.
    pub fn billing(&self) -> Result<&crate::partnership::PartnershipClient, Error> {
        self.billing
            .as_ref()
            .ok_or(Error::Unconfigured("Partnership"))
    }
}

fn read(key: &'static str) -> Result<Zeroizing<String>, Error> {
    env::var(key)
        .map(Zeroizing::new)
        .map_err(|_| Error::Environment(key))
}

impl Builder {
    /// Load configured groups. Missing members of a selected group are errors.
    pub fn from_env(mut self) -> Result<Self, Error> {
        #[cfg(any(feature = "embedded", feature = "service-account"))]
        if env::var_os("OP_SERVICE_ACCOUNT_TOKEN").is_some() {
            self.service = Some(read("OP_SERVICE_ACCOUNT_TOKEN")?);
        }
        if env::var_os("OP_CONNECT_HOST").is_some() || env::var_os("OP_CONNECT_TOKEN").is_some() {
            self = self.connect(&read("OP_CONNECT_HOST")?, &read("OP_CONNECT_TOKEN")?);
        }
        #[cfg(any(feature = "users", feature = "events"))]
        if env::var_os("OP_ACCESS_TOKEN").is_some() {
            self = self.admin(
                &read("OP_API_HOST")?,
                &read("OP_ACCOUNT_ID")?,
                &read("OP_ACCESS_TOKEN")?,
            );
        } else if env::var_os("OP_CLIENT_ID").is_some()
            || env::var_os("OP_CLIENT_SECRET").is_some()
            || env::var_os("OP_API_HOST").is_some()
        {
            self = self.oauth(
                &read("OP_API_HOST")?,
                &read("OP_ACCOUNT_ID")?,
                &read("OP_CLIENT_ID")?,
                &read("OP_CLIENT_SECRET")?,
            );
        }
        #[cfg(feature = "partnership")]
        if env::var_os("OP_PARTNER_TOKEN").is_some() || env::var_os("OP_BILLING_HOST").is_some() {
            self = self.billing(&read("OP_BILLING_HOST")?, &read("OP_PARTNER_TOKEN")?);
        }
        Ok(self)
    }
    #[cfg(any(feature = "embedded", feature = "service-account"))]
    /// Use embedded authentication when enabled unless op_path selects the CLI.
    pub fn service_account(mut self, token: &str) -> Self {
        self.service = Some(Zeroizing::new(token.to_owned()));
        self
    }
    #[cfg(feature = "service-account")]
    /// Pin the trusted CLI executable by absolute path instead of using PATH.
    pub fn op_path(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.op_path = Some(path.into());
        self
    }
    /// Additional attempts for transient GET failures. Defaults to zero.
    pub fn max_retries(mut self, count: u8) -> Self {
        self.config.max_retries = count;
        self
    }
    /// Set the timeout for each HTTP request on every configured client.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }
    /// Set the Connect root and token.
    pub fn connect(mut self, host: &str, token: &str) -> Self {
        self.connect = Some((host.into(), Zeroizing::new(token.to_owned())));
        self
    }
    #[cfg(any(feature = "users", feature = "events"))]
    /// Use an OAuth application to renew admin access tokens on demand.
    pub fn oauth(mut self, host: &str, account: &str, id: &str, secret: &str) -> Self {
        self.admin = Some((
            host.into(),
            account.into(),
            Credentials::Application(id.into(), Zeroizing::new(secret.to_owned())),
        ));
        self
    }
    #[cfg(any(feature = "users", feature = "events"))]
    /// Set the regional API root, account ID and a caller-managed access token.
    pub fn admin(mut self, host: &str, account: &str, token: &str) -> Self {
        self.admin = Some((
            host.into(),
            account.into(),
            Credentials::Token(Zeroizing::new(token.to_owned())),
        ));
        self
    }
    #[cfg(feature = "partnership")]
    /// Set the partner billing root and token.
    pub fn billing(mut self, host: &str, token: &str) -> Self {
        self.billing = Some((host.into(), Zeroizing::new(token.to_owned())));
        self
    }
    /// Validate settings and create connection pools without sending requests.
    pub fn build(self) -> Result<OnePassword, Error> {
        let connect = self
            .connect
            .map(|(host, token)| self.config.bearer(&host, &token))
            .transpose()?;
        #[cfg(any(feature = "users", feature = "events"))]
        let admin = self
            .admin
            .map(|(host, account, token)| {
                crate::validate_id(&account)?;
                Ok::<_, Error>(crate::AdminClient {
                    auth: match token {
                        Credentials::Token(value) => {
                            crate::auth::Auth::Fixed(self.config.bearer(&host, &value)?)
                        }
                        Credentials::Application(id, secret) => {
                            crate::auth::Auth::managed(&host, &id, &secret, self.config.clone())?
                        }
                    },
                    account,
                })
            })
            .transpose()?;
        #[cfg(feature = "partnership")]
        let billing = self
            .billing
            .map(|(host, token)| {
                self.config
                    .bearer(&host, &token)
                    .map(crate::partnership::PartnershipClient)
            })
            .transpose()?;
        let configured = connect.is_some();
        #[cfg(feature = "embedded")]
        let (embedded, remaining) = {
            #[cfg(feature = "service-account")]
            let use_cli = self.op_path.is_some();
            #[cfg(not(feature = "service-account"))]
            let use_cli = false;
            if use_cli {
                (None, self.service)
            } else {
                (
                    self.service
                        .map(|token| crate::embedded::Account::new(token, self.config.timeout))
                        .transpose()?,
                    None,
                )
            }
        };
        #[cfg(feature = "embedded")]
        let configured = configured || embedded.is_some() || remaining.is_some();
        #[cfg(all(feature = "service-account", not(feature = "embedded")))]
        let remaining = self.service;
        #[cfg(feature = "service-account")]
        let service = remaining
            .map(|token| {
                crate::ServiceAccount::configured(token, self.op_path, self.config.timeout)
            })
            .transpose()?;
        #[cfg(feature = "service-account")]
        let configured = configured || service.is_some();
        #[cfg(any(feature = "users", feature = "events"))]
        let configured = configured || admin.is_some();
        #[cfg(feature = "partnership")]
        let configured = configured || billing.is_some();
        if !configured {
            return Err(Error::Unconfigured("any API"));
        }
        Ok(OnePassword {
            connect,
            #[cfg(feature = "embedded")]
            embedded,
            #[cfg(feature = "service-account")]
            service,
            #[cfg(any(feature = "users", feature = "events"))]
            admin,
            #[cfg(feature = "partnership")]
            billing,
        })
    }
}
