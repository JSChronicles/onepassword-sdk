use crate::{Error, Page};
use futures_util::{Stream, stream};
use std::collections::HashSet;

pub(crate) fn pages<T, F, Fut>(
    initial: Option<&str>,
    fetch: F,
) -> impl Stream<Item = Result<Page<T>, Error>>
where
    F: Fn(Option<String>) -> Fut,
    Fut: Future<Output = Result<Page<T>, Error>>,
{
    let state = (Some(initial.map(str::to_owned)), HashSet::new(), fetch);
    stream::try_unfold(state, |(cursor, mut seen, fetch)| async move {
        let Some(token) = cursor else { return Ok(None) };
        if let Some(value) = &token
            && !seen.insert(value.clone())
        {
            return Err(Error::PaginationLoop);
        }
        let page = fetch(token).await?;
        let next = page
            .next_page_token
            .clone()
            .filter(|s| !s.is_empty())
            .map(Some);
        Ok(Some((page, (next, seen, fetch))))
    })
}
