# English (default) locale for examples/l2_advanced

-brand = CleverSync
    .gender = neuter

# Parameterized term calls (default fallback & explicit grammatical case)
brand-default = { -brand }
install-prompt = Install { -brand(case: "accusative") } now
settings-title = Settings for { -brand(case: "genitive") }
running-notice = Running with { -brand(case: "dative") }

# Term attribute as compile-time selector (zero dead branches in generated code)
brand-ready = { -brand.gender ->
    [masculine] { -brand } is ready (m).
    [feminine] { -brand } is ready (f).
   *[neuter] { -brand } is ready to use.
}

# Acyclic message & attribute composition + transitive parameter propagation + Bidi isolation
sync-status =
    .ready = Ready
    .pending = { $count ->
        [0] no pending changes
        [one] 1 pending change
       *[other] { $count } pending changes
    }

sync-banner = { -brand }: { sync-status.ready }
sync-alias = { sync-status.ready }
user-sync-summary = { $user } has { sync-status.pending }.

# 2-level nested selector: $gender (Enum) x $count (I64 CLDR plural with [0] override)
shared-photos = { $gender ->
    [female] { $count ->
        [0] { $user } has not shared any photos yet.
        [one] { $user } shared her photo.
       *[other] { $user } shared her { $count } photos.
    }
    [male] { $count ->
        [0] { $user } has not shared any photos yet.
        [one] { $user } shared his photo.
       *[other] { $user } shared his { $count } photos.
    }
   *[other] { $count ->
        [0] { $user } has not shared any photos yet.
        [one] { $user } shared their photo.
       *[other] { $user } shared their { $count } photos.
    }
}
