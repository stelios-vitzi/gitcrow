//! Built-in .gitignore templates for common languages, frameworks, editors and
//! operating systems. They ship inside the binary so adding one never needs the network.

pub struct Template {
    pub name: &'static str,
    pub group: &'static str,
    pub rules: &'static str,
}

pub const GROUPS: [&str; 4] = ["Languages", "Frameworks", "Editors & tools", "Operating systems"];

pub const TEMPLATES: &[Template] = &[
    // ── Languages ────────────────────────────────────────────────────
    Template {
        name: "Rust",
        group: "Languages",
        rules: "/target/\n**/*.rs.bk\n*.pdb\n",
    },
    Template {
        name: "Node",
        group: "Languages",
        rules: "node_modules/\nnpm-debug.log*\nyarn-debug.log*\nyarn-error.log*\npnpm-debug.log*\n.npm/\n.yarn/cache/\n.pnp.*\n.eslintcache\n*.tsbuildinfo\ncoverage/\ndist/\n.env\n.env.local\n.env.*.local\n",
    },
    Template {
        name: "Python",
        group: "Languages",
        rules: "__pycache__/\n*.py[cod]\n*$py.class\n*.so\n.Python\nbuild/\ndist/\n*.egg-info/\n.eggs/\n.venv/\nvenv/\nenv/\n.pytest_cache/\n.mypy_cache/\n.ruff_cache/\n.tox/\n.coverage\nhtmlcov/\n.ipynb_checkpoints/\n.env\n",
    },
    Template {
        name: "Go",
        group: "Languages",
        rules: "*.exe\n*.exe~\n*.dll\n*.so\n*.dylib\n*.test\n*.out\ngo.work\ngo.work.sum\nvendor/\n",
    },
    Template {
        name: "Java",
        group: "Languages",
        rules: "*.class\n*.jar\n*.war\n*.ear\n*.nar\n*.log\nhs_err_pid*\nreplay_pid*\ntarget/\nbuild/\n.gradle/\n!gradle/wrapper/gradle-wrapper.jar\n",
    },
    Template {
        name: "Kotlin",
        group: "Languages",
        rules: "*.class\n*.jar\n.gradle/\nbuild/\n.kotlin/\nout/\n",
    },
    Template {
        name: "C / C++",
        group: "Languages",
        rules: "*.o\n*.obj\n*.ko\n*.elf\n*.a\n*.lib\n*.so\n*.so.*\n*.dylib\n*.dll\n*.exe\n*.out\n*.app\n*.pdb\n*.ilk\n*.d\n*.gch\n*.pch\nbuild/\ncmake-build-*/\nCMakeFiles/\nCMakeCache.txt\ncompile_commands.json\n",
    },
    Template {
        name: "C# / .NET",
        group: "Languages",
        rules: "[Bb]in/\n[Oo]bj/\n[Dd]ebug/\n[Rr]elease/\n*.user\n*.suo\n*.userprefs\n*.rsuser\n.vs/\nTestResults/\n*.nupkg\n*.snupkg\npackages/\nproject.lock.json\nartifacts/\n",
    },
    Template {
        name: "Swift",
        group: "Languages",
        rules: ".build/\nPackages/\n*.xcodeproj/xcuserdata/\n*.xcworkspace/xcuserdata/\nDerivedData/\n*.ipa\n*.dSYM.zip\n*.dSYM\nPods/\nCarthage/Build/\n",
    },
    Template {
        name: "Ruby",
        group: "Languages",
        rules: "*.gem\n*.rbc\n.bundle/\nvendor/bundle/\n.config\ncoverage/\npkg/\ntmp/\nlog/\n.byebug_history\n",
    },
    Template {
        name: "PHP",
        group: "Languages",
        rules: "vendor/\ncomposer.phar\n.phpunit.result.cache\n.php-cs-fixer.cache\n.env\n",
    },
    Template {
        name: "Dart",
        group: "Languages",
        rules: ".dart_tool/\n.packages\nbuild/\npubspec_overrides.yaml\ndoc/api/\n",
    },
    Template {
        name: "Elixir",
        group: "Languages",
        rules: "/_build/\n/cover/\n/deps/\n/doc/\nerl_crash.dump\n*.ez\n*.beam\n",
    },
    Template {
        name: "Haskell",
        group: "Languages",
        rules: "dist/\ndist-newstyle/\n.stack-work/\n*.hi\n*.o\ncabal.project.local*\n.ghc.environment.*\n",
    },
    Template {
        name: "Zig",
        group: "Languages",
        rules: ".zig-cache/\nzig-cache/\nzig-out/\n",
    },
    Template {
        name: "LaTeX",
        group: "Languages",
        rules: "*.aux\n*.lof\n*.log\n*.lot\n*.fls\n*.out\n*.toc\n*.fmt\n*.fot\n*.cb\n*.cb2\n*.bbl\n*.bcf\n*.blg\n*.run.xml\n*.synctex.gz\n*.fdb_latexmk\n",
    },
    // ── Frameworks ───────────────────────────────────────────────────
    Template {
        name: "React / Vite",
        group: "Frameworks",
        rules: "node_modules/\ndist/\ndist-ssr/\nbuild/\n*.local\n.vite/\n",
    },
    Template {
        name: "Next.js",
        group: "Frameworks",
        rules: "node_modules/\n.next/\nout/\nbuild/\n.vercel/\nnext-env.d.ts\n*.tsbuildinfo\n.env*.local\n",
    },
    Template {
        name: "Nuxt",
        group: "Frameworks",
        rules: "node_modules/\n.nuxt/\n.output/\n.data/\n.nitro/\n.cache/\ndist/\n",
    },
    Template {
        name: "Angular",
        group: "Frameworks",
        rules: "node_modules/\ndist/\ntmp/\nout-tsc/\n.angular/cache/\n.sass-cache/\n",
    },
    Template {
        name: "SvelteKit",
        group: "Frameworks",
        rules: "node_modules/\n.svelte-kit/\nbuild/\n.output/\n.vercel/\n.netlify/\n",
    },
    Template {
        name: "Astro",
        group: "Frameworks",
        rules: "node_modules/\ndist/\n.astro/\n",
    },
    Template {
        name: "Django",
        group: "Frameworks",
        rules: "*.log\nlocal_settings.py\ndb.sqlite3\ndb.sqlite3-journal\nmedia/\nstaticfiles/\n",
    },
    Template {
        name: "Rails",
        group: "Frameworks",
        rules: "/log/*\n/tmp/*\n/storage/*\n/public/assets\n/public/packs\n/node_modules\n/config/master.key\n.byebug_history\n",
    },
    Template {
        name: "Laravel",
        group: "Frameworks",
        rules: "/vendor/\n/node_modules/\n/public/build\n/public/hot\n/public/storage\n/storage/*.key\n.env\n.phpunit.result.cache\n",
    },
    Template {
        name: "Flutter",
        group: "Frameworks",
        rules: ".dart_tool/\n.flutter-plugins\n.flutter-plugins-dependencies\n.pub-cache/\n.pub/\nbuild/\n*.iml\n/android/app/debug\n/android/app/profile\n/android/app/release\n",
    },
    Template {
        name: "Android",
        group: "Frameworks",
        rules: "*.apk\n*.aab\n*.ap_\n*.dex\n.gradle/\nbuild/\nlocal.properties\ncaptures/\n.externalNativeBuild/\n.cxx/\n*.jks\n*.keystore\n",
    },
    Template {
        name: "Expo / React Native",
        group: "Frameworks",
        rules: "node_modules/\n.expo/\n.expo-shared/\ndist/\nweb-build/\nios/Pods/\nandroid/.gradle/\n*.jks\n*.p8\n*.p12\n*.key\n*.mobileprovision\n",
    },
    Template {
        name: "Unity",
        group: "Frameworks",
        rules: "/[Ll]ibrary/\n/[Tt]emp/\n/[Oo]bj/\n/[Bb]uild/\n/[Bb]uilds/\n/[Ll]ogs/\n/[Uu]ser[Ss]ettings/\n*.csproj\n*.sln\n*.pidb\n*.booproj\n*.unityproj\n",
    },
    Template {
        name: "Godot",
        group: "Frameworks",
        rules: ".godot/\n.import/\nexport.cfg\nexport_presets.cfg\n*.translation\n.mono/\ndata_*/\n",
    },
    Template {
        name: "Unreal Engine",
        group: "Frameworks",
        rules: "Binaries/\nDerivedDataCache/\nIntermediate/\nSaved/\n.vs/\n*.VC.db\n*.opensdf\n*.sdf\n*.suo\n",
    },
    Template {
        name: "Terraform",
        group: "Frameworks",
        rules: "**/.terraform/*\n*.tfstate\n*.tfstate.*\ncrash.log\ncrash.*.log\n*.tfvars\n*.tfvars.json\noverride.tf\noverride.tf.json\n.terraformrc\nterraform.rc\n",
    },
    // ── Editors & tools ──────────────────────────────────────────────
    Template {
        name: "VS Code",
        group: "Editors & tools",
        rules: ".vscode/*\n!.vscode/settings.json\n!.vscode/tasks.json\n!.vscode/launch.json\n!.vscode/extensions.json\n*.code-workspace\n.history/\n",
    },
    Template {
        name: "JetBrains",
        group: "Editors & tools",
        rules: ".idea/\n*.iml\n*.ipr\n*.iws\nout/\n.fleet/\n",
    },
    Template {
        name: "Visual Studio",
        group: "Editors & tools",
        rules: ".vs/\n*.suo\n*.user\n*.userosscache\n*.sln.docstates\nipch/\n*.aps\n*.ncb\n*.opendb\n*.VC.db\n",
    },
    Template {
        name: "Vim",
        group: "Editors & tools",
        rules: "[._]*.s[a-v][a-z]\n[._]*.sw[a-p]\n[._]s[a-rt-v][a-z]\n[._]ss[a-gi-z]\n[._]sw[a-p]\nSession.vim\n.netrwhist\n*~\ntags\n",
    },
    Template {
        name: "Emacs",
        group: "Editors & tools",
        rules: "*~\n\\#*\\#\n/.emacs.desktop\n/.emacs.desktop.lock\n*.elc\n.\\#*\n.projectile\n",
    },
    Template {
        name: "Xcode",
        group: "Editors & tools",
        rules: "xcuserdata/\n*.xcscmblueprint\n*.xccheckout\nDerivedData/\n*.moved-aside\n*.hmap\n",
    },
    Template {
        name: "Docker",
        group: "Editors & tools",
        rules: ".docker/\ndocker-compose.override.yml\n",
    },
    Template {
        name: "Environment files",
        group: "Editors & tools",
        rules: ".env\n.env.*\n!.env.example\n",
    },
    Template {
        name: "Logs & temp files",
        group: "Editors & tools",
        rules: "*.log\nlogs/\n*.tmp\n*.temp\n*.bak\n*.swp\n",
    },
    // ── Operating systems ────────────────────────────────────────────
    Template {
        name: "macOS",
        group: "Operating systems",
        rules: ".DS_Store\n.AppleDouble\n.LSOverride\n._*\n.Spotlight-V100\n.Trashes\n.fseventsd\n.DocumentRevisions-V100\n.TemporaryItems\n",
    },
    Template {
        name: "Windows",
        group: "Operating systems",
        rules: "Thumbs.db\nThumbs.db:encryptable\nehthumbs.db\nehthumbs_vista.db\n*.stackdump\n[Dd]esktop.ini\n$RECYCLE.BIN/\n*.lnk\n",
    },
    Template {
        name: "Linux",
        group: "Operating systems",
        rules: "*~\n.fuse_hidden*\n.directory\n.Trash-*\n.nfs*\n",
    },
];

pub fn find(name: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_unique_and_grouped() {
        let mut names = std::collections::HashSet::new();
        for t in TEMPLATES {
            assert!(names.insert(t.name), "duplicate template {}", t.name);
            assert!(GROUPS.contains(&t.group), "unknown group for {}", t.name);
            assert!(t.rules.ends_with('\n') && !t.rules.contains('\r'));
        }
    }
}
