//! Deterministic fuzz-like tests (fixed seed, 50,000 inputs each) for `AeadChannel::open`,
//! `CpaceSession::process_peer_message`, and `CpaceSession::verify_peer_confirmation`.

use crate::cpace::{self, POINT_SIZE, TAG_SIZE};
use crate::{AeadChannel, CpaceSession, Error, GroupRole, Parameters, SessionKeys};

const INPUTS: usize = 50_000;

struct SeededRng(u64);

impl SeededRng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let bytes = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
    }

    fn next_len(&mut self, max: usize, special: &[usize]) -> usize {
        let pick = (self.next_u64() % 10) as usize;
        if pick < special.len() {
            special[pick]
        } else {
            (self.next_u64() as usize) % (max + 1)
        }
    }
}

fn fixed_params(role: GroupRole) -> Parameters {
    Parameters {
        role,
        join_key: "aZ09bY".to_owned(),
        guest_id: vec![0x11; 16],
        host_id: vec![0x22; 16],
        group_id: vec![0x33; 16],
        sid: vec![0x44; 16],
    }
}

#[test]
fn aead_open_fuzz_like_50000_inputs() {
    let mut rng = SeededRng(0x1234_5678_9abc_def0);
    let mut buf = Vec::with_capacity(128);
    for i in 0..INPUTS {
        let len = rng.next_len(128, &[0, 15, 16, 17, 32, 64]);
        buf.resize(len, 0);
        rng.fill(&mut buf);

        let keys = SessionKeys {
            guest_to_host: [0x5a; SessionKeys::KEY_SIZE],
            host_to_guest: [0xa5; SessionKeys::KEY_SIZE],
        };
        let role = if i % 2 == 0 {
            GroupRole::Host
        } else {
            GroupRole::Guest
        };
        let mut channel = AeadChannel::new(role, keys);
        assert!(channel.open(&buf).is_none());
        assert!(channel.has_failed());
        assert!(channel.open(&buf).is_none());
    }
}

#[test]
fn cpace_process_peer_message_fuzz_like_50000_inputs() {
    let mut rng = SeededRng(0x0fed_cba9_8765_4321);
    let scalar_a = [0x17u8; 32];
    let scalar_b = [0x29u8; 32];

    let mut guest_probe = CpaceSession::new(fixed_params(GroupRole::Guest));
    let ya = guest_probe
        .create_message_with_fixed_scalar(&scalar_a)
        .unwrap();
    let mut host_probe = CpaceSession::new(fixed_params(GroupRole::Host));
    let yb = host_probe
        .create_message_with_fixed_scalar(&scalar_b)
        .unwrap();

    let mut buf = Vec::with_capacity(64);
    for i in 0..INPUTS {
        let (role, scalar, own_point) = if i % 2 == 0 {
            (GroupRole::Guest, &scalar_a, &ya)
        } else {
            (GroupRole::Host, &scalar_b, &yb)
        };
        if i % 1000 == 0 {
            buf.resize(POINT_SIZE, 0);
            buf.copy_from_slice(own_point);
        } else {
            let len = rng.next_len(64, &[0, 31, 32, 33]);
            buf.resize(len, 0);
            rng.fill(&mut buf);
        }

        let mut session = CpaceSession::new(fixed_params(role));
        assert_eq!(
            session.create_message_with_fixed_scalar(scalar).unwrap(),
            *own_point
        );
        let result = session.process_peer_message(&buf);
        if buf.len() == POINT_SIZE
            && cpace::is_acceptable_point(&buf)
            && buf.as_slice() != own_point
        {
            assert!(result.is_ok());
            assert!(!session.has_failed());
            assert!(session.take_session_keys().is_none());
        } else {
            assert_eq!(result, Err(Error::InvalidPoint));
            assert!(session.has_failed());
            assert_eq!(session.error(), Some(Error::InvalidPoint));
        }
    }
}

#[test]
fn cpace_verify_peer_confirmation_fuzz_like_50000_inputs() {
    let mut rng = SeededRng(0xdead_beef_cafe_babe);
    let scalar_a = [0x31u8; 32];
    let scalar_b = [0x42u8; 32];

    let mut guest_probe = CpaceSession::new(fixed_params(GroupRole::Guest));
    let ya = guest_probe
        .create_message_with_fixed_scalar(&scalar_a)
        .unwrap();
    let mut host_probe = CpaceSession::new(fixed_params(GroupRole::Host));
    let yb = host_probe
        .create_message_with_fixed_scalar(&scalar_b)
        .unwrap();

    let mut buf = Vec::with_capacity(96);
    for i in 0..INPUTS {
        let (role, scalar, peer_point) = if i % 2 == 0 {
            (GroupRole::Guest, &scalar_a, &yb)
        } else {
            (GroupRole::Host, &scalar_b, &ya)
        };
        let len = rng.next_len(96, &[0, 32, TAG_SIZE - 1, TAG_SIZE, TAG_SIZE + 1]);
        buf.resize(len, 0);
        rng.fill(&mut buf);

        let mut session = CpaceSession::new(fixed_params(role));
        session.create_message_with_fixed_scalar(scalar).unwrap();
        session.process_peer_message(peer_point).unwrap();

        assert_eq!(
            session.verify_peer_confirmation(&buf),
            Err(Error::ConfirmationFailed)
        );
        assert!(session.has_failed());
        assert_eq!(session.error(), Some(Error::ConfirmationFailed));
        assert!(session.take_session_keys().is_none());
        assert_eq!(
            session.verify_peer_confirmation(&buf),
            Err(Error::WrongState)
        );
        assert_eq!(session.error(), Some(Error::ConfirmationFailed));
    }
}
