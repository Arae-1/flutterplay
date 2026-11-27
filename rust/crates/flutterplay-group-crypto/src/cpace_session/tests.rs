//! Port of `tst_cpacesession.cpp`, plus negative tests.

use super::*;
use crate::tests::support::hex;

fn random_bytes(size: usize) -> Vec<u8> {
    let mut data = vec![0u8; size];
    getrandom::fill(&mut data).unwrap();
    data
}

/// The scalars of the draft, Appendix B.3.2 and B.3.3.
fn draft_ya() -> [u8; 32] {
    hex("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08")
        .try_into()
        .unwrap()
}
fn draft_yb() -> [u8; 32] {
    hex("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d")
        .try_into()
        .unwrap()
}

#[derive(Clone)]
struct Setup {
    join_key: String,
    guest_id: Vec<u8>,
    host_id: Vec<u8>,
    group_id: Vec<u8>,
    sid: Vec<u8>,
}

impl Setup {
    fn new() -> Self {
        Self {
            join_key: "aZ09bY".to_string(),
            guest_id: random_bytes(16),
            host_id: random_bytes(16),
            group_id: random_bytes(16),
            sid: random_bytes(16),
        }
    }

    fn parameters(&self, role: GroupRole) -> Parameters {
        Parameters {
            role,
            join_key: self.join_key.clone(),
            guest_id: self.guest_id.clone(),
            host_id: self.host_id.clone(),
            group_id: self.group_id.clone(),
            sid: self.sid.clone(),
        }
    }
}

/// Run the whole handshake. The guest and the host get their own set up, so that a test can change one value.
struct Handshake {
    guest: CpaceSession,
    host: CpaceSession,
    ya: [u8; 32],
    yb: [u8; 32],
}

impl Handshake {
    fn new(guest_setup: &Setup, host_setup: &Setup, fixed_scalars: bool) -> Self {
        let mut guest = CpaceSession::new(guest_setup.parameters(GroupRole::Guest));
        let mut host = CpaceSession::new(host_setup.parameters(GroupRole::Host));
        let (ya, yb) = if fixed_scalars {
            (
                guest.create_message_with_fixed_scalar(&draft_ya()).unwrap(),
                host.create_message_with_fixed_scalar(&draft_yb()).unwrap(),
            )
        } else {
            (
                guest.create_message().unwrap(),
                host.create_message().unwrap(),
            )
        };
        Self {
            guest,
            host,
            ya,
            yb,
        }
    }

    /// Exchange the points. Return true when both sides derived their keys.
    fn exchange(&mut self) -> bool {
        let host_ok = self.host.process_peer_message(&self.ya).is_ok();
        let guest_ok = self.guest.process_peer_message(&self.yb).is_ok();
        host_ok && guest_ok
    }

    /// Exchange the tags in the order of the design. Return true when both sides confirm.
    fn confirm(&mut self) -> bool {
        let host_tag = self.host.local_confirmation().unwrap();
        let guest_ok = self.guest.verify_peer_confirmation(&host_tag).is_ok();
        guest_ok
            && self
                .host
                .verify_peer_confirmation(&self.guest.local_confirmation().unwrap())
                .is_ok()
    }
}

fn same_keys(first: &SessionKeys, second: &SessionKeys) -> bool {
    first.guest_to_host == second.guest_to_host && first.host_to_guest == second.host_to_guest
}

#[test]
fn both_sides_get_the_same_keys() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.exchange());
    assert!(handshake.confirm());
    assert!(handshake.guest.is_confirmed());
    assert!(handshake.host.is_confirmed());

    let guest_keys = handshake.guest.take_session_keys().unwrap();
    let host_keys = handshake.host.take_session_keys().unwrap();
    assert!(same_keys(&guest_keys, &host_keys));
    assert_ne!(guest_keys.guest_to_host, guest_keys.host_to_guest);
}

#[test]
fn fixed_scalars_give_the_same_keys_as_the_schedule() {
    // The vectors of the draft prove the functions of cpace.
    // This test checks the order of the session against the same functions with the scalars of the draft.
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, true);

    let ci = cpace::lv_cat(&[
        &setup.guest_id,
        &setup.host_id,
        &setup.group_id,
        cpace::PROTOCOL_VERSION,
    ]);
    let generator = cpace::calculate_generator(b"aZ09bY", &ci, &setup.sid);
    assert_eq!(
        handshake.ya,
        cpace::scalar_mult_vfy(&draft_ya(), &generator).unwrap()
    );
    assert_eq!(
        handshake.yb,
        cpace::scalar_mult_vfy(&draft_yb(), &generator).unwrap()
    );

    let k = cpace::scalar_mult_vfy(&draft_ya(), &handshake.yb).unwrap();
    let isk = cpace::intermediate_session_key(
        &setup.sid,
        &k,
        &cpace::transcript_ir(&handshake.ya, &[], &handshake.yb, &[]),
    );
    let mac_key = cpace::mac_key(&setup.sid, &*isk).unwrap();
    let expected = cpace::derive_session_keys(&setup.sid, &*isk).unwrap();

    assert!(handshake.exchange());
    assert_eq!(
        handshake.host.local_confirmation().unwrap(),
        cpace::confirmation_tag(&*mac_key, &handshake.yb, &[])
    );
    assert!(handshake.confirm());
    assert_eq!(
        handshake.guest.local_confirmation().unwrap(),
        cpace::confirmation_tag(&*mac_key, &handshake.ya, &[])
    );
    let keys = handshake.guest.take_session_keys().unwrap();
    assert!(same_keys(&keys, &expected));
}

#[test]
fn two_instances_in_one_process_agree() {
    let setup = Setup::new();
    let mut first = Handshake::new(&setup, &setup, false);
    let mut second = Handshake::new(&setup, &setup, false);
    assert!(first.exchange() && first.confirm());
    assert!(second.exchange() && second.confirm());
    let keys_first = first.guest.take_session_keys().unwrap();
    let keys_second = second.guest.take_session_keys().unwrap();
    // The scalars are random, so the messages differ, but each pair agrees.
    assert_ne!(first.ya, second.ya);
    assert_ne!(keys_first.guest_to_host, keys_second.guest_to_host);
}

#[test]
fn fixed_scalars_give_repeatable_keys() {
    let setup = Setup::new();
    let mut first = Handshake::new(&setup, &setup, true);
    let mut second = Handshake::new(&setup, &setup, true);
    assert!(first.exchange() && first.confirm());
    assert!(second.exchange() && second.confirm());
    assert_eq!(
        first.guest.take_session_keys().unwrap().guest_to_host,
        second.host.take_session_keys().unwrap().guest_to_host
    );
}

#[test]
fn different_sid_gives_different_keys() {
    let setup = Setup::new();
    let other = Setup {
        sid: random_bytes(16),
        ..setup.clone()
    };
    let mut first = Handshake::new(&setup, &setup, true);
    let mut second = Handshake::new(&other, &other, true);
    assert!(first.exchange() && first.confirm());
    assert!(second.exchange() && second.confirm());
    let keys_first = first.guest.take_session_keys().unwrap();
    let keys_second = second.guest.take_session_keys().unwrap();
    assert_ne!(keys_first.guest_to_host, keys_second.guest_to_host);
    assert_ne!(keys_first.host_to_guest, keys_second.host_to_guest);
    assert_ne!(first.ya, second.ya);
}

#[test]
fn mismatch_fails_confirmation() {
    type Change = fn(&mut Setup);
    let changes: [(&str, Change); 5] = [
        ("join key", |setup| setup.join_key = "aZ09bX".to_string()),
        ("sid", |setup| setup.sid = random_bytes(16)),
        ("guest id", |setup| setup.guest_id = random_bytes(16)),
        ("host id", |setup| setup.host_id = random_bytes(16)),
        ("group id", |setup| setup.group_id = random_bytes(16)),
    ];
    for (name, change) in changes {
        let guest_setup = Setup::new();
        let mut host_setup = guest_setup.clone();
        change(&mut host_setup);

        // The points are valid. The mismatch shows only in the tags.
        let mut guest_first = Handshake::new(&guest_setup, &host_setup, false);
        assert!(guest_first.exchange(), "{name}");
        let host_tag = guest_first.host.local_confirmation().unwrap();
        assert_eq!(
            guest_first.guest.verify_peer_confirmation(&host_tag),
            Err(Error::ConfirmationFailed),
            "{name}"
        );
        assert_eq!(
            guest_first.guest.error(),
            Some(Error::ConfirmationFailed),
            "{name}"
        );
        assert!(guest_first.guest.local_confirmation().is_none(), "{name}");
        assert!(guest_first.guest.take_session_keys().is_none(), "{name}");

        // An attacker can send any tag. The API does not give a guest tag before the host tag is correct.
        let mut host_check = Handshake::new(&guest_setup, &host_setup, false);
        assert!(host_check.exchange(), "{name}");
        assert_eq!(
            host_check
                .host
                .verify_peer_confirmation(&[1u8; cpace::TAG_SIZE]),
            Err(Error::ConfirmationFailed),
            "{name}"
        );
        assert_eq!(
            host_check.host.error(),
            Some(Error::ConfirmationFailed),
            "{name}"
        );
        assert!(host_check.host.take_session_keys().is_none(), "{name}");
    }
}

#[test]
fn wrong_tag_of_either_side_fails() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.exchange());
    let mut tag = handshake.host.local_confirmation().unwrap();
    tag[10] ^= 1;
    assert!(handshake.guest.verify_peer_confirmation(&tag).is_err());
    assert!(handshake.guest.has_failed());
    let good_tag = handshake.host.local_confirmation().unwrap();
    assert!(handshake.guest.verify_peer_confirmation(&good_tag).is_err());
    assert_eq!(handshake.guest.error(), Some(Error::ConfirmationFailed));

    let mut other = Handshake::new(&setup, &setup, false);
    assert!(other.exchange());
    assert!(other.host.verify_peer_confirmation(&[]).is_err());
    let mut short_tag = Handshake::new(&setup, &setup, false);
    assert!(short_tag.exchange());
    assert!(short_tag.host.verify_peer_confirmation(&[0u8; 32]).is_err());
}

#[test]
fn every_bit_of_the_tag_counts() {
    let setup = Setup::new();
    for position in [0usize, 31, 63] {
        let mut handshake = Handshake::new(&setup, &setup, false);
        assert!(handshake.exchange());
        let mut tag = handshake.host.local_confirmation().unwrap();
        tag[position] ^= 0x80;
        assert_eq!(
            handshake.guest.verify_peer_confirmation(&tag),
            Err(Error::ConfirmationFailed)
        );
    }
}

#[test]
fn tag_of_the_same_side_is_rejected() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.exchange());
    // A host that gets its own tag back (a loop) shall fail.
    let own_tag = handshake.host.local_confirmation().unwrap();
    assert!(handshake.host.verify_peer_confirmation(&own_tag).is_err());
}

#[test]
fn invalid_points_are_rejected() {
    let cases: [(&str, Vec<u8>); 6] = [
        ("identity", vec![0u8; 32]),
        (
            "invalid encoding",
            hex("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c"),
        ),
        ("all ones", vec![0xff; 32]),
        ("too short", vec![1u8; 31]),
        ("too long", vec![1u8; 33]),
        ("empty", Vec::new()),
    ];
    let setup = Setup::new();
    for (name, point) in cases {
        for role in [GroupRole::Guest, GroupRole::Host] {
            let mut session = CpaceSession::new(setup.parameters(role));
            assert!(session.create_message().is_ok());
            assert_eq!(
                session.process_peer_message(&point),
                Err(Error::InvalidPoint),
                "{name}"
            );
            assert_eq!(session.error(), Some(Error::InvalidPoint), "{name}");
            assert!(session.has_failed(), "{name}");
            assert!(session.local_confirmation().is_none(), "{name}");
            assert!(session.take_session_keys().is_none(), "{name}");
        }
    }
}

#[test]
fn small_order_style_points_are_rejected() {
    // Encodings with a set sign bit or a value not below the field prime are not canonical ristretto255 points.
    let mut high_bit = [0u8; 32];
    high_bit[0] = 1;
    high_bit[31] = 0x80;
    let mut over_prime = [0xffu8; 32];
    over_prime[31] = 0x7f;
    let setup = Setup::new();
    for point in [high_bit, over_prime] {
        let mut session = CpaceSession::new(setup.parameters(GroupRole::Host));
        assert!(session.create_message().is_ok());
        assert_eq!(
            session.process_peer_message(&point),
            Err(Error::InvalidPoint)
        );
    }
}

#[test]
fn calls_in_the_wrong_order_fail() {
    let setup = Setup::new();
    {
        let mut session = CpaceSession::new(setup.parameters(GroupRole::Guest));
        assert!(session.process_peer_message(&[1u8; 32]).is_err());
        assert_eq!(session.error(), Some(Error::WrongState));
    }
    {
        let mut session = CpaceSession::new(setup.parameters(GroupRole::Guest));
        assert!(session.verify_peer_confirmation(&[0u8; 64]).is_err());
        assert_eq!(session.error(), Some(Error::WrongState));
    }
    {
        let mut session = CpaceSession::new(setup.parameters(GroupRole::Host));
        assert!(session.create_message().is_ok());
        assert!(session.create_message().is_err());
        assert_eq!(session.error(), Some(Error::WrongState));
    }
}

#[test]
fn a_second_peer_message_fails() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.exchange());
    assert_eq!(
        handshake.host.process_peer_message(&handshake.ya),
        Err(Error::WrongState)
    );
    assert!(handshake.host.has_failed());
}

#[test]
fn guest_tag_waits_for_the_host_tag() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.exchange());
    assert!(handshake.guest.local_confirmation().is_none());
    assert!(handshake.host.local_confirmation().is_some());
    let host_tag = handshake.host.local_confirmation().unwrap();
    assert!(handshake.guest.verify_peer_confirmation(&host_tag).is_ok());
    assert!(handshake.guest.local_confirmation().is_some());
}

#[test]
fn keys_are_not_available_before_confirmation_and_only_once() {
    let setup = Setup::new();
    let mut handshake = Handshake::new(&setup, &setup, false);
    assert!(handshake.host.take_session_keys().is_none());
    assert!(handshake.exchange());
    assert!(handshake.host.take_session_keys().is_none());
    assert!(handshake.confirm());
    assert!(handshake.host.take_session_keys().is_some());
    assert!(handshake.host.take_session_keys().is_none());
    assert!(handshake.host.is_confirmed());
}

#[test]
fn invalid_parameters() {
    type Change = fn(&mut Parameters);
    let changes: [(&str, Change); 5] = [
        ("join key", |parameters| {
            parameters.join_key = "short".to_string()
        }),
        ("guest id", |parameters| {
            parameters.guest_id = vec![b'a'; 15]
        }),
        ("host id", |parameters| parameters.host_id = vec![b'a'; 17]),
        ("group id", |parameters| parameters.group_id.clear()),
        ("sid", |parameters| parameters.sid = vec![b'a'; 8]),
    ];
    for (name, change) in changes {
        let mut parameters = Setup::new().parameters(GroupRole::Guest);
        change(&mut parameters);
        let mut session = CpaceSession::new(parameters);
        assert!(session.has_failed(), "{name}");
        assert_eq!(session.error(), Some(Error::InvalidParameters), "{name}");
        assert!(session.create_message().is_err(), "{name}");
        assert_eq!(session.error(), Some(Error::InvalidParameters), "{name}");
    }
}

#[test]
fn the_first_error_stays() {
    let setup = Setup::new();
    let mut session = CpaceSession::new(setup.parameters(GroupRole::Host));
    assert!(session.create_message().is_ok());
    assert_eq!(
        session.process_peer_message(&[0u8; 32]),
        Err(Error::InvalidPoint)
    );
    assert_eq!(
        session.process_peer_message(&[0u8; 32]),
        Err(Error::WrongState)
    );
    assert_eq!(session.error(), Some(Error::InvalidPoint));
}

#[test]
fn a_shared_secret_of_the_identity_is_rejected() {
    // A valid point times a nonzero scalar is never the identity in a prime-order group.
    // Only the scalar zero gives the identity. The session draws no zero scalar.
    // The fixed zero scalar shall fail.
    let setup = Setup::new();
    let mut session = CpaceSession::new(setup.parameters(GroupRole::Guest));
    assert_eq!(
        session.create_message_with_fixed_scalar(&[0u8; 32]),
        Err(Error::CryptoFailure)
    );
    assert!(session.has_failed());
}

#[test]
fn debug_output_hides_keys() {
    let keys = SessionKeys {
        guest_to_host: [0xab; 32],
        host_to_guest: [0xcd; 32],
    };
    let text = format!("{keys:?}");
    assert!(!text.contains("ab") && !text.contains("171") && !text.contains("205"));
}

#[test]
fn peer_point_equal_to_own_point_is_rejected() {
    let setup = Setup::new();
    for role in [GroupRole::Guest, GroupRole::Host] {
        let mut session = CpaceSession::new(setup.parameters(role));
        let own_point = session.create_message().unwrap();
        assert_eq!(
            session.process_peer_message(&own_point),
            Err(Error::InvalidPoint)
        );
        assert_eq!(session.error(), Some(Error::InvalidPoint));
        assert!(session.has_failed());
        assert!(session.local_confirmation().is_none());
        assert!(session.take_session_keys().is_none());
    }
}

#[test]
fn password_mismatch_fails_both_roles_with_computed_tags() {
    let guest_setup = Setup::new();
    let mut host_setup = guest_setup.clone();
    host_setup.join_key = "aZ09bX".to_string();

    // Compute genuine Ta from the guest's side using fixed scalars, even though CpaceSession does
    // not release Ta before Tb is verified.
    let mut guest = CpaceSession::new(guest_setup.parameters(GroupRole::Guest));
    let mut host = CpaceSession::new(host_setup.parameters(GroupRole::Host));
    let ya = guest.create_message_with_fixed_scalar(&draft_ya()).unwrap();
    let yb = host.create_message_with_fixed_scalar(&draft_yb()).unwrap();

    assert!(host.process_peer_message(&ya).is_ok());
    assert!(guest.process_peer_message(&yb).is_ok());

    let k_guest = cpace::scalar_mult_vfy(&draft_ya(), &yb).unwrap();
    let transcript = cpace::transcript_ir(&ya, &[], &yb, &[]);
    let isk_guest = cpace::intermediate_session_key(&guest_setup.sid, &k_guest, &transcript);
    let mac_guest = cpace::mac_key(&guest_setup.sid, &*isk_guest).unwrap();
    let ta_guest = cpace::confirmation_tag(&*mac_guest, &ya, &[]);

    let tb_host = host.local_confirmation().unwrap();
    assert_eq!(
        guest.verify_peer_confirmation(&tb_host),
        Err(Error::ConfirmationFailed)
    );
    assert_eq!(guest.error(), Some(Error::ConfirmationFailed));
    assert!(guest.has_failed());
    assert!(guest.local_confirmation().is_none());
    assert!(guest.take_session_keys().is_none());

    assert_eq!(
        host.verify_peer_confirmation(&ta_guest),
        Err(Error::ConfirmationFailed)
    );
    assert_eq!(host.error(), Some(Error::ConfirmationFailed));
    assert!(host.has_failed());
    assert!(host.take_session_keys().is_none());
}

#[test]
fn random_scalar_redraws_zero_and_handles_rng_failure() {
    let mut draws = vec![[0u8; 64], [7u8; 64]].into_iter();
    let scalar = CpaceSession::random_scalar_from(|buf| {
        if let Some(chunk) = draws.next() {
            buf.copy_from_slice(&chunk);
            true
        } else {
            false
        }
    })
    .unwrap();
    assert!(scalar.iter().any(|&b| b != 0));
    assert_eq!(draws.count(), 0);

    assert!(CpaceSession::random_scalar_from(|_| false).is_none());
}
