/// `data` as the bytes of a stream and the sizes of the reads it comes in:
/// the first eight bytes, taken in turn, each at least one.
pub(crate) fn split(data: &[u8]) -> Option<(&[u8], impl Iterator<Item = &[u8]>)> {
    let (sizes, mut rest) = data.split_first_chunk::<8>()?;
    let stream = rest;
    let mut sizes = sizes.iter().cycle();
    let chunks = std::iter::from_fn(move || {
        let size = usize::from(*sizes.next()?).max(1).min(rest.len());
        let (chunk, after) = rest.split_at(size);
        rest = after;
        (!chunk.is_empty()).then_some(chunk)
    });
    Some((stream, chunks))
}
