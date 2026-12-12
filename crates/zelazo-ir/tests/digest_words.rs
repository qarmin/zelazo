use zelazo_ir::{Digest, Node, Token};

fn of_bytes(bytes: &[u8]) -> u64 {
    let mut digest = Digest::default();
    digest.bytes(bytes);
    digest.finish()
}

#[test]
fn a_change_of_any_byte_of_a_text_of_any_length_changes_its_digest() {
    for len in 0..=40 {
        let text: Vec<u8> = (0..len).map(|at| b'a' + (at % 26) as u8).collect();
        let base = of_bytes(&text);
        for at in 0..len {
            let mut changed = text.clone();
            if let Some(byte) = changed.get_mut(at) {
                *byte = b'#';
            }
            assert_ne!(of_bytes(&changed), base, "{len} bytes, byte {at}");
        }
        let longer = [text.as_slice(), &[0]].concat();
        assert_ne!(of_bytes(&longer), base, "{len} bytes and a zero after them");
    }
}

#[test]
fn keys_and_tokens_of_every_kind_tell_nodes_apart() {
    let keys = [
        "k",
        "row-0000000000000000001",
        "row-0000000000000000002",
        "row-00000000000000000001",
    ];
    let digests: Vec<u64> = keys.iter().map(|key| Node::container(*key).digest()).collect();
    for (at, digest) in digests.iter().enumerate() {
        assert_eq!(
            digests.iter().filter(|other| *other == digest).count(),
            1,
            "{}",
            keys[at]
        );
    }
    let with = |token: Token| {
        let mut node = Node::container("k");
        node.style.fill = Some(token);
        node.digest()
    };
    static SURFACE: &str = "color.surface";
    static ACCENT: &str = "color.accent";
    assert_eq!(with(Token::new(SURFACE)), with(Token::new(SURFACE)));
    assert_ne!(with(Token::new(SURFACE)), with(Token::new(ACCENT)));
    assert_eq!(with(Token::from("color.surface")), with(Token::from("color.surface")));
    assert_ne!(with(Token::from("color.surface")), with(Token::from("color.accent")));
    assert_ne!(with(Token::new(SURFACE)), Node::container("k").digest());
}
