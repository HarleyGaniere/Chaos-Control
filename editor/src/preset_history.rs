//! Fingerprints of earlier versions of the bundled presets, so an untouched old copy in the
//! presets folder can be told apart from one the user edited. Add a line here whenever a
//! bundled preset changes (see `presets::fingerprint`).

pub const OLD_VERSIONS: &[(&str, u64)] = &[
    ("FabFilter/Micro.toml", 0x87228e2bb72cf6eb),
    ("FabFilter/Pro-C 2.toml", 0x2a11efe1df7e1ecb),
    ("FabFilter/Pro-DS.toml", 0xf4eb31119f94d29f),
    ("FabFilter/Pro-G.toml", 0x24ec6545412a6a9a),
    ("FabFilter/Pro-L 2.toml", 0x6f4c52b1ff45bfb4),
    ("FabFilter/Pro-MB.toml", 0x64dc7c88e13a9920),
    ("FabFilter/Pro-Q 3.toml", 0x6a45f667fb344ee7),
    ("FabFilter/Pro-R 2.toml", 0x284a8adaf416ffca),
    ("FabFilter/Pro-R.toml", 0x92c9e27784d7aaa3),
    ("FabFilter/Saturn 2.toml", 0x26e5294f09202e7c),
    ("FabFilter/Simplon.toml", 0x21ffa24d817e8001),
    ("FabFilter/Timeless 3.toml", 0x0448d2e723fec5db),
    ("FabFilter/Volcano 3.toml", 0x383a8ad0544a5414),
];
