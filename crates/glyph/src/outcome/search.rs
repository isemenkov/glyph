use crate::files::walk::{Listed, RankDone};
use crate::find::{FindDone, PromptDone};
use crate::grep::Grepped;
use crate::words::WordsDone;

/// Matches, words, file lists and rankings.
#[derive(Debug)]
pub(crate) enum SearchOutcome {
    Found(FindDone),
    PromptFound(PromptDone),
    Words(WordsDone),
    Listed(Listed),
    Grepped(Grepped),
    Ranked(RankDone),
}
