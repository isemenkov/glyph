use crate::app::RemoteEvent;

/// What the ssh connection and its config tell.
#[derive(Debug)]
pub(crate) enum RemoteOutcome {
    Event(RemoteEvent),
    /// The ssh config's hosts, read for the prompt of read `seq`.
    SshHosts {
        seq: u64,
        hosts: Vec<String>,
    },
}
