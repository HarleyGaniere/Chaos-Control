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
    ("FabFilter/Micro.toml", 0x6186849fc35b80f2),
    ("FabFilter/One.toml", 0x970826dbfc00daa6),
    ("FabFilter/Pro-C 2.toml", 0x35ed8a5ca1f1fc4c),
    ("FabFilter/Pro-G.toml", 0xc5e64bf1668493dd),
    ("FabFilter/Pro-L 2.toml", 0xfcd7f67d40d2d661),
    ("FabFilter/Pro-MB.toml", 0x5fd43017eb87b3c5),
    ("FabFilter/Pro-Q 3.toml", 0xc68abf8fcdc4259b),
    ("FabFilter/Simplon.toml", 0x7012a59b4a5ac792),
    ("FabFilter/Timeless 3.toml", 0xdf87603b34585fde),
    ("FabFilter/Twin 3.toml", 0xdeab10c0fa0e273b),
    ("FabFilter/Volcano 3.toml", 0xf8b4b3c4016ececf),
];

/// Page fingerprints (`presets::page_fingerprint`) of earlier versions of the bundled presets, so
/// a page loaded from an old version shows "Use latest preset" while a customized page doesn't.
/// Add the current versions here whenever a bundled preset changes (see the ignored test
/// `print_page_fingerprints`).
pub const OLD_PAGES: &[(&str, u64)] = &[
    ("Micro", 0xc84c0e43378bbac2),
    ("Micro", 0xd7d5270bdf1318fc),
    ("One", 0x4b74690dc9825568),
    ("Pro-C 2", 0x2d10f307da08d7e1),
    ("Pro-C 2", 0xf14a05669bef5acd),
    ("Pro-DS", 0xc07a9d77bc2461b3),
    ("Pro-G", 0xbbb436f77474b849),
    ("Pro-G", 0xbd958bf6a3af18d5),
    ("Pro-L 2", 0x0babc7480b798b08),
    ("Pro-L 2", 0xfe2c9632ba0a5a16),
    ("Pro-MB", 0xdf45440e1fb6104a),
    ("Pro-MB", 0xe0aaff2b17402828),
    ("Pro-Q 3", 0x38c1b2854b4c6402),
    ("Pro-Q 3", 0xdb79b16235bad5d3),
    ("Pro-R 2", 0xdb8a2992a987f75f),
    ("Pro-R", 0x93cc3e86c6cf56ef),
    ("Saturn 2", 0x7a371a8a217b0521),
    ("Simplon", 0x25825dde7bb00c18),
    ("Simplon", 0x324c234aa9c13d56),
    ("Timeless 3", 0x47bc4d2de6f8954c),
    ("Timeless 3", 0xd881b18d05c6d492),
    ("Twin 3", 0x6111eb647806aa20),
    ("Volcano 3", 0x9022dda162cef2fe),
    ("Volcano 3", 0xa4c7598aaf7a1e60),
];
