-brand = { $case ->
   *[nominative] Сервис CleverPay
    [accusative] Сервис CleverPay
    [genitive] Сервиса CleverPay
}
    .gender = masculine

# --- Pure L1/L2 messages (zero L10nFormatter overhead) ---

app-title = { -brand }

brand-settings = Настройки { -brand(case: "genitive") }

brand-ready = { -brand } { -brand.gender ->
    [masculine] готов
   *[other] готово
} к работе.

service-status =
    .ready = Готово

service-banner = { -brand }: { service-status.ready }

# --- Plural selectors with zero L10nFormatter overhead ---

# @param count: Decimal
plain-unit-selector = { $count ->
    [one] Одна единица
    [few] Несколько единиц
    [many] Много единиц
   *[other] Дробное количество единиц
}

# @param count: I64
fixed-scale-selector = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] Целая единица
    [few] Несколько целых единиц
    [many] Много целых единиц
   *[other] Дробная фиксированная единица
}

# --- L3 NUMBER(...) formatting ---

invoice-total = Итого к оплате: { NUMBER($amount, style: "currency", currency: "RUB", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

settlement-amount = Расчёт: { NUMBER($amount, style: "currency", currency: "RUB", currencyDisplay: "code", minimumFractionDigits: 2) }

discount-rate = Скидка: { NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }

# @param id: U64
reference-code = Заказ №{ NUMBER($id, useGrouping: "false") }

precise-weight = Вес: { NUMBER($kg, useGrouping: "false", minimumFractionDigits: 2, maximumFractionDigits: 2) } кг

# @param count: I64
credit-points = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] { NUMBER($count, minimumFractionDigits: 2) } балл
    [few] { NUMBER($count, minimumFractionDigits: 2) } балла
    [many] { NUMBER($count, minimumFractionDigits: 2) } баллов
   *[other] { NUMBER($count, minimumFractionDigits: 2) } балла
}

base-fee-notice = Базовый лимит: { NUMBER(1234.5, minimumFractionDigits: 2) }

# --- L3 DATETIME(...) formatting ---

scheduled-payout = Выплата запланирована: { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") }

statement-date = Дата выписки: { DATETIME($date, weekday: "short", year: "numeric", month: "long", day: "numeric") }

# --- Transitive message ref & audit receipt ---

invoice-summary = Счёт для { $customer } — { invoice-total }

audit-receipt = Аудиторская квитанция: { NUMBER($amount, style: "currency", currency: "EUR", minimumFractionDigits: 2) } ({ DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") })
