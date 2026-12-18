# Russian (ru) locale for examples/l2_advanced

-brand = { $case ->
    [accusative] Службу CleverSync
    [genitive] Службы CleverSync
    [prepositional] Службе CleverSync
   *[nominative] Служба CleverSync
}
    .gender = feminine

brand-default = { -brand }
install-prompt = Установите { -brand(case: "accusative") } сейчас
settings-title = Настройки { -brand(case: "genitive") }
running-notice = Работает в { -brand(case: "prepositional") }

brand-ready = { -brand } { -brand.gender ->
    [masculine] готов к работе.
    [feminine] готова к работе.
   *[neuter] готово к работе.
}

sync-status =
    .ready = Готово
    .pending = { $count ->
        [0] нет ожидающих изменений
        [one] { $count } ожидающее изменение
        [few] { $count } ожидающих изменения
        [many] { $count } ожидающих изменений
       *[other] { $count } ожидающих изменений
    }

sync-banner = { -brand }: { sync-status.ready }
sync-alias = { sync-status.ready }
user-sync-summary = У { $user }: { sync-status.pending }.

shared-photos = { $gender ->
    [female] { $count ->
        [0] { $user } ещё не загрузила фотографии.
        [one] { $user } загрузила { $count } фотографию.
        [few] { $user } загрузила { $count } фотографии.
        [many] { $user } загрузила { $count } фотографий.
       *[other] { $user } загрузила { $count } фото.
    }
    [male] { $count ->
        [0] { $user } ещё не загрузил фотографии.
        [one] { $user } загрузил { $count } фотографию.
        [few] { $user } загрузил { $count } фотографии.
        [many] { $user } загрузил { $count } фотографий.
       *[other] { $user } загрузил { $count } фото.
    }
   *[other] { $count ->
        [0] { $user } ещё не загрузили фотографии.
        [one] { $user } загрузили { $count } фотографию.
        [few] { $user } загрузили { $count } фотографии.
        [many] { $user } загрузили { $count } фотографий.
       *[other] { $user } загрузили { $count } фото.
    }
}
