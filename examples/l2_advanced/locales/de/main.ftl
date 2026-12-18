# German (de) locale for examples/l2_advanced

-brand = { $case ->
    [accusative] den CleverSync-Dienst
    [dative] dem CleverSync-Dienst
    [genitive] des CleverSync-Dienstes
   *[nominative] der CleverSync-Dienst
}
    .gender = masculine

brand-default = { -brand }
install-prompt = Installieren Sie { -brand(case: "accusative") } jetzt
settings-title = Einstellungen { -brand(case: "genitive") }
running-notice = Läuft mit { -brand(case: "dative") }

brand-ready = { -brand } — { -brand.gender ->
    [masculine] er ist einsatzbereit.
    [feminine] sie ist einsatzbereit.
   *[neuter] es ist einsatzbereit.
}

sync-status =
    .ready = Bereit
    .pending = { $count ->
        [0] keine ausstehenden Änderungen
        [one] 1 ausstehende Änderung
       *[other] { $count } ausstehende Änderungen
    }

sync-banner = { -brand }: { sync-status.ready }
sync-alias = { sync-status.ready }
user-sync-summary = { $user } hat { sync-status.pending }.

shared-photos = { $gender ->
    [female] { $count ->
        [0] { $user } hat noch keine Fotos geteilt.
        [one] { $user } hat ihr Foto geteilt.
       *[other] { $user } hat ihre { $count } Fotos geteilt.
    }
    [male] { $count ->
        [0] { $user } hat noch keine Fotos geteilt.
        [one] { $user } hat sein Foto geteilt.
       *[other] { $user } hat seine { $count } Fotos geteilt.
    }
   *[other] { $count ->
        [0] { $user } hat noch keine Fotos geteilt.
        [one] { $user } hat ein Foto geteilt.
       *[other] { $user } hat { $count } Fotos geteilt.
    }
}
