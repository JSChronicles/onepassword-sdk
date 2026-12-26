use crate::{Client, ClientConfig, Error};
use std::{env, fmt, time::Duration};

/// Configured API clients. Credentials stay bound to their respective hosts.
#[derive(Clone)]
pub struct OnePassword {
    connect: Option<Client>,
    #[cfg(any(feature = "users", feature = "events"))]
    admin: Option<crate::AdminClient>,
    #[cfg(feature = "partnership")]
    billing: Option<crate::partnership::PartnershipClient>,
}

/// Configure only the APIs your application uses.
#[derive(Default)]
pub struct Builder {
    config: ClientConfig,
    connect: Option<(String, String)>,
    #[cfg(any(feature = "users", feature = "events"))]
    admin: Option<(String, String, String)>,
    #[cfg(feature = "partnership")]
    billing: Option<(String, String)>,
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

fn read(key: &'static str) -> Result<String, Error> {
    env::var(key).map_err(|_| Error::Environment(key))
}

impl Builder {
    /// Load configured groups. Missing members of a selected group are errors.
    pub fn from_env(mut self) -> Result<Self, Error> {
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
        }
        #[cfg(feature = "partnership")]
        if env::var_os("OP_PARTNER_TOKEN").is_some() || env::var_os("OP_BILLING_HOST").is_some() {
            self = self.billing(&read("OP_BILLING_HOST")?, &read("OP_PARTNER_TOKEN")?);
        }
        Ok(self)
    }
    /// Set the timeout for each HTTP request on every configured client.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.config.timeout = timeout;
        self
    }
    /// Set the Connect root and token.
    pub fn connect(mut self, host: &str, token: &str) -> Self {
        self.connect = Some((host.into(), token.into()));
        self
    }
    #[cfg(any(feature = "users", feature = "events"))]
    /// Set the regional API root, account ID and a caller-managed access token.
    pub fn admin(mut self, host: &str, account: &str, token: &str) -> Self {
        self.admin = Some((host.into(), account.into(), token.into()));
        self
    }
    #[cfg(feature = "partnership")]
    /// Set the partner billing root and token.
    pub fn billing(mut self, host: &str, token: &str) -> Self {
        self.billing = Some((host.into(), token.into()));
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
                    client: self.config.bearer(&host, &token)?,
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
        #[cfg(any(feature = "users", feature = "events"))]
        let configured = configured || admin.is_some();
        #[cfg(feature = "partnership")]
        let configured = configured || billing.is_some();
        if !configured {
            return Err(Error::Unconfigured("any API"));
        }
        Ok(OnePassword {
            connect,
            #[cfg(any(feature = "users", feature = "events"))]
            admin,
            #[cfg(feature = "partnership")]
            billing,
        })
    }
}
