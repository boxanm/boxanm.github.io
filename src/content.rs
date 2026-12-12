//! All text shown on the website lives here. Edit this file to update the site;
//! no other file needs to change for content updates.

/// A `key  value` row on the About page.
pub struct Fact {
    pub key: &'static str,
    pub value: &'static str,
}

/// A timeline entry (experience, education).
pub struct Entry {
    /// Bold part, e.g. a role or degree.
    pub title: &'static str,
    /// Organisation / place, shown in the accent color after the title.
    pub org: &'static str,
    /// Right-aligned date range; empty to omit.
    pub dates: &'static str,
    pub bullets: &'static [&'static str],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PubKind {
    Journal,
    Conference,
    Workshop,
}

impl PubKind {
    pub const ALL: [PubKind; 3] = [PubKind::Journal, PubKind::Conference, PubKind::Workshop];

    pub fn heading(self) -> &'static str {
        match self {
            PubKind::Journal => "JOURNALS",
            PubKind::Conference => "CONFERENCES",
            PubKind::Workshop => "WORKSHOPS",
        }
    }
}

pub struct Publication {
    pub kind: PubKind,
    pub year: u16,
    pub title: &'static str,
    /// Full author list; occurrences of [`ME`] are highlighted.
    pub authors: &'static str,
    /// Journal / conference / workshop name (rendered in italics).
    pub venue: &'static str,
    /// Status or presentation type, e.g. "under review"; empty to omit.
    pub note: &'static str,
    /// arXiv identifier, e.g. "2603.08433"; empty if none.
    pub arxiv: &'static str,
    /// DOI of the published version, e.g. "10.1109/TFR.2025.3566694"; empty
    /// if none. ⏎ opens it in preference to the preprint.
    pub doi: &'static str,
}

/// A photo on the gallery page. `file` names an image (JPEG or PNG) in
/// `assets/gallery/`. The build makes web-sized copies of it automatically.
pub struct GalleryPhoto {
    pub file: &'static str,
    /// Shown under the photo, and read out by screen readers.
    pub caption: &'static str,
}

/// A link row under the facts on the About page. `url` may be `mailto:` or
/// `https://`.
pub struct Link {
    pub key: &'static str,
    pub label: &'static str,
    pub url: &'static str,
}

// ───────────────────────────── identity ─────────────────────────────

pub const NAME: &str = "Matěj Boxan";
/// How the author's own name appears in author lists (highlighted).
pub const ME: &str = "M. Boxan";
/// Shell-style handle shown in the window title.
pub const USER_AT_HOST: &str = "matej@norlab";
pub const EMAIL: &str = "matej.boxan@norlab.ulaval.ca";

/// Short introduction on the About page.
/// NOTE: assembled from facts in the CV; feel free to rewrite in your own voice.
pub const BIO: &[&str] = &[
    "PhD student in Computer Science at Norlab, Université Laval. I work on \
     field robotics: perception and navigation for robots that have to keep \
     working through every season, from deep snow in subarctic forests to \
     10-metre-deep glacier moulins.",
    "95 days of field deployments since 2022, from a Hydro-Québec electrical \
     substation to the Athabasca Glacier with NASA JPL.",
];

pub const FACTS: &[Fact] = &[
    Fact {
        key: "Research",
        value: "Field robotics, Perception, Navigation, Multi-season conditions, Radar odometry",
    },
    Fact {
        key: "Applications",
        value: "Search & rescue, Dual-use, Long-term autonomy, Environmental monitoring",
    },
    Fact {
        key: "Languages",
        value: "Czech (native), English (proficient), French (advanced)",
    },
    Fact {
        key: "Scholarships",
        value: "IID, Mitacs",
    },
];

// ──────────────────────────── experience ────────────────────────────

pub const EXPERIENCE: &[Entry] = &[
    Entry {
        title: "Research Intern",
        org: "Norlab",
        dates: "Jan 2022 – Jul 2022",
        bullets: &["3D localization and mapping"],
    },
    Entry {
        title: "Research Intern",
        org: "Czech Institute of Informatics, Robotics and Cybernetics",
        dates: "Aug 2020 – Oct 2021",
        bullets: &["2D SLAM using NDT method on Jackal UGV platform"],
    },
    Entry {
        title: "Junior Software Engineer",
        org: "Kassow Robots",
        dates: "Aug 2019 – Jul 2020",
        bullets: &["Android front-end development, Python and Bash scripting"],
    },
    Entry {
        title: "Undergraduate Research Assistant",
        org: "Grenoble Informatics Laboratory",
        dates: "Feb 2019 – Jul 2019",
        bullets: &["Extension of existing PDDL planning algorithms to support durative actions"],
    },
];

// ──────────────────────────── education ─────────────────────────────

pub const EDUCATION: &[Entry] = &[
    Entry {
        title: "PhD in Computer Science",
        org: "Norlab, Université Laval, Quebec City, Canada",
        dates: "Jan 2023 – Present",
        bullets: &["Supervisors: François Pomerleau and Philippe Giguère"],
    },
    Entry {
        title: "Master's degree in Cybernetics and Robotics",
        org: "Faculty of Electrical Engineering, CTU in Prague, Czechia",
        dates: "Sep 2020 – Sep 2022",
        bullets: &["Graduated with honours"],
    },
    Entry {
        title: "Erasmus exchange",
        org: "Ensimag, Grenoble INP, France",
        dates: "Jan 2019 – Jul 2019",
        bullets: &[],
    },
    Entry {
        title: "Bachelor's degree in Cybernetics and Robotics",
        org: "Faculty of Electrical Engineering, CTU in Prague, Czechia",
        dates: "Sep 2016 – Jun 2020",
        bullets: &[],
    },
];

// ─────────────────────────── publications ───────────────────────────

pub const PUBLICATIONS: &[Publication] = &[
    Publication {
        kind: PubKind::Journal,
        year: 2026,
        title: "One year in a forest: Analyzing the challenges of autonomous navigation in subarctic environments",
        authors: "M. Boxan, N. Lauzon, V. Vannini, M. Turgeon-Roy, and F. Pomerleau",
        venue: "IEEE Transactions on Field Robotics",
        note: "under review",
        arxiv: "2608.27628",
        doi: "",
    },
    Publication {
        kind: PubKind::Journal,
        year: 2026,
        title: "Leveraging Image Generators to Address Data Scarcity: The Gen4Regen Dataset for Forest Regeneration Mapping",
        authors: "G. Jeanson, D.-A. Duclos, W. Larrivée-Hardy, N. Cochet, M. Boxan, A. Deschênes, F. Pomerleau, and P. Giguère",
        venue: "International Journal of Forest Research",
        note: "under review",
        arxiv: "2605.05627",
        doi: "",
    },
    Publication {
        kind: PubKind::Journal,
        year: 2026,
        title: "FoMo: A Multi-Season Dataset for Robot Navigation in Forêt Montmorency",
        authors: "M. Boxan, G. Jeanson, A. Krawciw, E. Daum, X. Qiao, S. Lilge, T. D. Barfoot, and F. Pomerleau",
        venue: "International Journal of Robotics Research",
        note: "",
        arxiv: "",
        doi: "10.1177/02783649261491481",
    },
    Publication {
        kind: PubKind::Journal,
        year: 2025,
        title: "Reproducible Evaluation of Camera Auto-Exposure Methods in the Field: Platform, Benchmark, and Lessons Learned",
        authors: "O. Gamache, J.-M. Fortin, M. Boxan, F. Pomerleau, and P. Giguère",
        venue: "IEEE Transactions on Field Robotics",
        note: "",
        arxiv: "",
        doi: "10.1109/TFR.2025.3566694",
    },
    Publication {
        kind: PubKind::Conference,
        year: 2027,
        title: "LiDAR-centered Odometry with Degeneracy-Aware Online Complementary Odometry Drift Estimation",
        authors: "V. Hulchuk, M. Boxan, G. Roland-Caverivière, J. Faigl, and F. Pomerleau",
        venue: "IEEE ICRA",
        note: "under review",
        arxiv: "",
        doi: "",
    },
    Publication {
        kind: PubKind::Conference,
        year: 2024,
        title: "Saturation-Aware Angular Velocity Estimation: Extending the Robustness of SLAM to Aggressive Motions",
        authors: "S.-P. Deschênes, D. Baril, M. Boxan, J. Laconte, P. Giguère, and F. Pomerleau",
        venue: "Proc. IEEE ICRA",
        note: "",
        arxiv: "",
        doi: "10.1109/ICRA57147.2024.10610361",
    },
    Publication {
        kind: PubKind::Conference,
        year: 2024,
        title: "Exposing the Unseen: Exposure Time Emulation for Offline Benchmarking of Vision Algorithms",
        authors: "O. Gamache, J.-M. Fortin, M. Boxan, M. Vaidis, F. Pomerleau, and P. Giguère",
        venue: "Proc. IEEE/RSJ IROS",
        note: "",
        arxiv: "",
        doi: "10.1109/IROS58592.2024.10803057",
    },
    Publication {
        kind: PubKind::Workshop,
        year: 2026,
        title: "Radar Odometry Subject to High Tilt Dynamics of Subarctic Environments",
        authors: "M. Boxan, W. Larrivé-Hardy, and F. Pomerleau",
        venue: "Radar In Robotics: New Frontiers, ICRA",
        note: "oral presentation",
        arxiv: "2604.19962",
        doi: "",
    },
    Publication {
        kind: PubKind::Workshop,
        year: 2026,
        title: "Towards high mobility in snow : Analyzing the effect of center of mass on deep snow locomotion",
        authors: "M. Turgeon-Roy, M. Boxan, M. Ounally, and F. Pomerleau",
        venue: "Workshop on Field Robotics, ICRA",
        note: "oral presentation",
        arxiv: "",
        doi: "",
    },
    Publication {
        kind: PubKind::Workshop,
        year: 2025,
        title: "Toward Teach and Repeat Across Seasonal Deep Snow Accumulation",
        authors: "M. Boxan, A. Krawciw, T. D. Barfoot, and F. Pomerleau",
        venue: "Workshop on Field Robotics, ICRA",
        note: "oral presentation",
        arxiv: "2505.01339",
        doi: "",
    },
    Publication {
        kind: PubKind::Workshop,
        year: 2024,
        title: "FoMo: A Proposal for a Multi-Season Dataset for Robot Navigation in Forêt Montmorency",
        authors: "M. Boxan, A. Krawciw, E. Daum, X. Qiao, S. Lilge, T. D. Barfoot, and F. Pomerleau",
        venue: "Workshop on Field Robotics, ICRA",
        note: "oral presentation",
        arxiv: "2404.13166",
        doi: "",
    },
    Publication {
        kind: PubKind::Workshop,
        year: 2024,
        title: "3D Mapping of Glacier Moulins: Challenges and lessons learned",
        authors: "W. Dubois, M. Boxan, J. Laconte, and F. Pomerleau",
        venue: "Workshop on Field Robotics, ICRA",
        note: "oral presentation",
        arxiv: "2404.18790",
        doi: "",
    },
];

// ───────────────────────────── gallery ──────────────────────────────

// The photos, in display order. To add one, put the file in assets/gallery/
// and add an entry here. Each caption is shown under its photo and in the
// viewer; keep it short (the grid shows at most two lines).
pub const GALLERY: &[GalleryPhoto] = &[
    GalleryPhoto {
        file: "1.jpeg",
        caption: "Lidar SLAM in degenerate environment under ULaval campus",
    },
    GalleryPhoto {
        file: "2.jpeg",
        caption: "Deployment with JPL NASA on a glacier in Alberta",
    },
    GalleryPhoto {
        file: "3.jpeg",
        caption: "Winter recordings of the FoMo dataset",
    },
    GalleryPhoto {
        file: "4.jpeg",
        caption: "Debugging in the wild",
    },
    GalleryPhoto {
        file: "5.jpeg",
        caption: "Off-trail navigation in deep snow",
    },
    GalleryPhoto {
        file: "6.jpeg",
        caption: "The final recording of the FoMo dataset saw some rain",
    },
    GalleryPhoto {
        file: "7.jpeg",
        caption: "Substation inspection platform tested in northern Quebec",
    },
    GalleryPhoto {
        file: "8.jpeg",
        caption: "Extrinsic calibration of a 80kg sensor rack",
    },
    GalleryPhoto {
        file: "9.jpg",
        caption: "Back to the tunnels, this time with Anybotics ANYmal",
    },
];

// ───────────────────────────── contact ──────────────────────────────

// The photo at the top right of the About page is `assets/profile.jpeg` (or
// .jpg / .png). Replace the file to change it, delete it for none.
/// What the profile photo shows, for screen readers.
pub const PROFILE_ALT: &str =
    "Matěj Boxan kneeling next to a legged robot on a rocky lookout above the forest";

pub const LINKS: &[Link] = &[
    Link {
        key: "Email",
        label: EMAIL,
        url: "mailto:matej.boxan@norlab.ulaval.ca",
    },
    // Add more profiles here, for example:
    // Link { key: "GitHub",   label: "github.com/<you>",  url: "https://github.com/<you>" },
    // Link { key: "Scholar",  label: "Google Scholar",    url: "https://scholar.google.com/citations?user=<id>" },
    // Link { key: "LinkedIn", label: "linkedin.com/in/<you>", url: "https://www.linkedin.com/in/<you>" },
];

pub const LOCATION: &str = "Quebec City, QC, Canada";
