use super::{Error, FUEL, limits, module};
use reqwest::{Client, Method, Url, header};
use std::collections::BTreeMap;
use tokio::sync::oneshot;
use wasmi::{Caller, Error as Trap, Instance, Linker, Store, StoreLimits};
use zeroize::{Zeroize, Zeroizing};

pub(super) type Bytes = Zeroizing<Vec<u8>>;
type Context<'a> = Caller<'a, Host>;
const ENV: &str = "extism:host/env";
const MAX: usize = 50 * 1024 * 1024;

fn trap() -> Trap {
    Trap::new("core host failure")
}

#[derive(Default)]
struct Frame {
    input: Bytes,
    output: Bytes,
    blocks: BTreeMap<u64, Bytes>,
    next: u64,
    failed: bool,
    invalid_token: bool,
    status: i32,
    headers: Bytes,
}
impl Frame {
    fn alloc(&mut self, len: u64) -> Result<u64, Trap> {
        let ptr = self.next + 1;
        self.next = ptr
            .checked_add(len)
            .filter(|&n| n <= 4 * MAX as u64)
            .ok_or_else(trap)?;
        if len > MAX as u64 || self.blocks.len() >= 65536 {
            return Err(trap());
        }
        self.blocks
            .insert(ptr, Zeroizing::new(vec![0; len as usize]));
        Ok(ptr)
    }
    fn insert(&mut self, bytes: Bytes) -> Result<u64, Trap> {
        let ptr = self.alloc(bytes.len() as u64)?;
        self.blocks.insert(ptr, bytes);
        Ok(ptr)
    }
    fn block(&self, ptr: u64) -> Result<&[u8], Trap> {
        if ptr == 0 {
            return Ok(&[]);
        }
        self.blocks.get(&ptr).map(|b| b.as_slice()).ok_or_else(trap)
    }
    fn at(&mut self, ptr: u64, n: usize) -> Result<&mut [u8], Trap> {
        let (&base, bytes) = self.blocks.range_mut(..=ptr).next_back().ok_or_else(trap)?;
        let start = usize::try_from(ptr - base).map_err(|_| trap())?;
        bytes
            .get_mut(start..start.checked_add(n).ok_or_else(trap)?)
            .ok_or_else(trap)
    }
}

struct Host {
    limits: StoreLimits,
    frame: Frame,
    http: Client,
    cancel: oneshot::Receiver<()>,
    offline: bool,
}

#[derive(serde::Deserialize)]
struct Request {
    url: String,
    method: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
}

fn endpoint(raw: &str) -> Result<Url, Trap> {
    let url = Url::parse(raw).map_err(|_| trap())?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !url.host_str().is_some_and(|host| {
            [".1password.com", ".1password.ca", ".1password.eu"]
                .iter()
                .any(|suffix| host.ends_with(suffix))
        })
    {
        return Err(trap());
    }
    Ok(url)
}

async fn send(client: &Client, request: Request, body: &[u8]) -> Result<(i32, Bytes, Bytes), Trap> {
    let url = endpoint(&request.url)?;
    let method = request
        .method
        .as_deref()
        .unwrap_or("GET")
        .parse::<Method>()
        .map_err(|_| trap())?;
    if !matches!(
        method,
        Method::GET | Method::POST | Method::PUT | Method::DELETE | Method::PATCH | Method::HEAD
    ) {
        return Err(trap());
    }
    let mut builder = client.request(method, url);
    for (key, val) in request.headers {
        let name = key.parse::<header::HeaderName>().map_err(|_| trap())?;
        if matches!(
            name,
            header::HOST
                | header::TRANSFER_ENCODING
                | header::CONNECTION
                | header::PROXY_AUTHORIZATION
        ) {
            return Err(trap());
        }
        if name != header::CONTENT_LENGTH {
            builder = builder.header(name, val);
        }
    }
    let mut response = builder
        .body(body.to_vec())
        .send()
        .await
        .map_err(|_| trap())?;
    let headers = response
        .headers()
        .iter()
        .filter_map(|(key, val)| Some((key.as_str(), val.to_str().ok()?)))
        .collect::<BTreeMap<_, _>>();
    let headers = Zeroizing::new(serde_json::to_vec(&headers).map_err(|_| trap())?);
    let mut bytes = Bytes::default();
    while let Some(chunk) = response.chunk().await.map_err(|_| trap())? {
        if bytes.len() + chunk.len() > MAX {
            return Err(trap());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((response.status().as_u16().into(), headers, bytes))
}

fn http(mut ctx: Context<'_>, req: u64, body: u64) -> Result<u64, Trap> {
    let host = ctx.data_mut();
    if host.offline {
        return Err(trap());
    }
    let frame = &mut host.frame;
    let request = serde_json::from_slice(frame.block(req)?).map_err(|_| trap())?;
    let body = frame.block(body)?;
    let (status, headers, response) = tokio::runtime::Handle::current().block_on(async {
        tokio::select! {
            biased;
            _=&mut host.cancel=>Err(trap()),
            response=send(&host.http,request,body)=>response,
        }
    })?;
    frame.status = status;
    frame.headers = headers;
    frame.insert(response)
}

fn input<const N: usize>(ctx: Context<'_>, ptr: u64) -> Result<[u8; N], Trap> {
    let start = usize::try_from(ptr).map_err(|_| trap())?;
    ctx.data()
        .frame
        .input
        .get(start..start.checked_add(N).ok_or_else(trap)?)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(trap)
}

fn link(linker: &mut Linker<Host>) -> Result<(), wasmi::errors::LinkerError> {
    linker.func_wrap(ENV, "alloc", |mut c: Context, n: u64| {
        c.data_mut().frame.alloc(n)
    })?;
    linker.func_wrap(ENV, "free", |mut c: Context, p: u64| {
        c.data_mut().frame.blocks.remove(&p);
    })?;
    for name in ["length", "length_unsafe"] {
        linker.func_wrap(ENV, name, |c: Context, p: u64| {
            c.data().frame.block(p).map(|b| b.len() as u64)
        })?;
    }
    linker.func_wrap(ENV, "input_length", |c: Context| {
        c.data().frame.input.len() as u64
    })?;
    linker.func_wrap(ENV, "input_load_u8", |c: Context, p: u64| {
        input::<1>(c, p).map(|b| u32::from(b[0]))
    })?;
    linker.func_wrap(ENV, "input_load_u64", |c: Context, p: u64| {
        input(c, p).map(u64::from_le_bytes)
    })?;
    linker.func_wrap(ENV, "load_u8", |mut c: Context, p: u64| {
        c.data_mut().frame.at(p, 1).map(|b| u32::from(b[0]))
    })?;
    linker.func_wrap(
        ENV,
        "load_u64",
        |mut c: Context, p: u64| -> Result<u64, Trap> {
            Ok(u64::from_le_bytes(
                c.data_mut()
                    .frame
                    .at(p, 8)?
                    .try_into()
                    .map_err(|_| trap())?,
            ))
        },
    )?;
    linker.func_wrap(ENV, "store_u8", |mut c: Context, p: u64, v: u32| {
        c.data_mut().frame.at(p, 1).map(|b| b[0] = v as u8)
    })?;
    linker.func_wrap(ENV, "store_u64", |mut c: Context, p: u64, v: u64| {
        c.data_mut()
            .frame
            .at(p, 8)
            .map(|b| b.copy_from_slice(&v.to_le_bytes()))
    })?;
    linker.func_wrap(
        ENV,
        "output_set",
        |mut c: Context, p: u64, n: u64| -> Result<(), Trap> {
            let frame = &mut c.data_mut().frame;
            frame.output = Zeroizing::new(
                frame
                    .block(p)?
                    .get(..usize::try_from(n).map_err(|_| trap())?)
                    .ok_or_else(trap)?
                    .to_vec(),
            );
            Ok(())
        },
    )?;
    linker.func_wrap(ENV, "error_set", |mut c: Context, p: u64| {
        let frame = &mut c.data_mut().frame;
        frame.failed = p != 0;
        #[derive(serde::Deserialize)]
        struct Failure {
            name: String,
        }
        frame.invalid_token = frame
            .block(p)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Failure>(bytes).ok())
            .is_some_and(|err| err.name == "ServiceAccountTokenParsing");
    })?;
    linker.func_wrap(ENV, "http_request", http)?;
    linker.func_wrap(ENV, "http_status_code", |c: Context| c.data().frame.status)?;
    linker.func_wrap(ENV, "http_headers", |mut c: Context| {
        let frame = &mut c.data_mut().frame;
        frame.insert(frame.headers.clone())
    })?;
    linker.func_wrap(
        "op-extism-core",
        "random_fill_imported",
        |mut c: Context, n: u32| -> Result<u64, Trap> {
            let frame = &mut c.data_mut().frame;
            let ptr = frame.alloc(n.into())?;
            getrandom::fill(frame.at(ptr, n as usize)?).map_err(|_| trap())?;
            Ok(ptr)
        },
    )?;
    for namespace in ["op-now", "zxcvbn"] {
        linker.func_wrap(namespace, "unix_time_milliseconds_imported", || {
            jiff::Timestamp::now().as_millisecond()
        })?;
    }
    linker.func_wrap("op-time", "utc_offset_seconds", || {
        i64::from(jiff::Zoned::now().offset().seconds())
    })?;
    Ok(())
}

pub(super) struct Runtime {
    store: Store<Host>,
    instance: Instance,
}
impl Runtime {
    pub fn new(offline: bool) -> Result<Self, Error> {
        let module = module()?;
        let mut linker = Linker::new(module.engine());
        link(&mut linker).map_err(|_| Error::CoreFailed)?;
        let host = Host {
            limits: limits(),
            frame: Frame::default(),
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .build()
                .map_err(|_| Error::Transport)?,
            offline,
            cancel: oneshot::channel().1,
        };
        let mut store = Store::new(module.engine(), host);
        store.limiter(|h| &mut h.limits);
        store.set_fuel(FUEL).map_err(|_| Error::CoreFailed)?;
        let instance = linker
            .instantiate_and_start(&mut store, module)
            .map_err(|_| Error::CoreFailed)?;
        Ok(Self { store, instance })
    }
    pub fn cancellation(&mut self, receiver: oneshot::Receiver<()>) {
        self.store.data_mut().cancel = receiver;
    }
    pub fn call(&mut self, name: &str, input: Bytes) -> Result<Bytes, Error> {
        if input.len() > MAX {
            return Err(Error::InvalidConfig);
        }
        self.store.set_fuel(FUEL).map_err(|_| Error::CoreFailed)?;
        self.store.data_mut().frame.input = input;
        let status = self
            .instance
            .get_typed_func::<(), i32>(&self.store, name)
            .and_then(|func| func.call(&mut self.store, ()));
        let frame = std::mem::take(&mut self.store.data_mut().frame);
        if frame.invalid_token {
            return Err(Error::InvalidToken);
        }
        if !matches!(status, Ok(0)) || frame.failed {
            return Err(Error::CoreFailed);
        }
        Ok(frame.output)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(memory) = self.instance.get_memory(&self.store, "memory") {
            memory.data_mut(&mut self.store).zeroize();
        }
    }
}
