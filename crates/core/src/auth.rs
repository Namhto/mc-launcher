//! Microsoft sign-in. Only the app's identity is here so far; the sign-in itself starts with
//! story E3-1.

/// The Application (client) ID that identifies the launcher to Microsoft. It is set in
/// `.cargo/config.toml` and is not a secret. The launcher is a public client: there is no client
/// secret anywhere.
pub const MICROSOFT_CLIENT_ID: &str = env!(
    "MC_LAUNCHER_MICROSOFT_CLIENT_ID",
    "MC_LAUNCHER_MICROSOFT_CLIENT_ID is set in .cargo/config.toml: run cargo inside the repository"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_id_has_the_shape_microsoft_gives_it() {
        let groups: Vec<_> = MICROSOFT_CLIENT_ID.split('-').collect();

        let lengths: Vec<_> = groups.iter().map(|group| group.len()).collect();
        assert_eq!(
            lengths,
            [8, 4, 4, 4, 12],
            "client ID: {MICROSOFT_CLIENT_ID}"
        );
        assert!(
            groups.concat().bytes().all(|b| b.is_ascii_hexdigit()),
            "client ID: {MICROSOFT_CLIENT_ID}"
        );
    }
}
