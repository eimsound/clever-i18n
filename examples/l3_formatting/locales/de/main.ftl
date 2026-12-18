-brand = { $case ->
   *[nominative] der CleverPay-Dienst
    [accusative] den CleverPay-Dienst
    [genitive] des CleverPay-Dienstes
}
    .gender = masculine

# --- Pure L1/L2 messages (zero L10nFormatter overhead) ---

app-title = { -brand }

brand-settings = Einstellungen { -brand(case: "genitive") }

brand-ready = { -brand } — { -brand.gender ->
    [masculine] er
   *[other] es
} ist aktiv.

service-status =
    .ready = Bereit

service-banner = { -brand }: { service-status.ready }

# --- Plural selectors with zero L10nFormatter overhead ---

# @param count: Decimal
plain-unit-selector = { $count ->
    [one] Einzelne Einheit
   *[other] Mehrere oder gebrochene Einheiten
}

# @param count: I64
fixed-scale-selector = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] Einzelne feste Einheit
   *[other] Mehrere feste Einheiten
}

# --- L3 NUMBER(...) formatting ---

invoice-total = Gesamtbetrag: { NUMBER($amount, style: "currency", currency: "EUR", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

settlement-amount = Abrechnung: { NUMBER($amount, style: "currency", currency: "EUR", currencyDisplay: "code", minimumFractionDigits: 2) }

discount-rate = Rabatt: { NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }

# @param id: U64
reference-code = Bestellung #{ NUMBER($id, useGrouping: "false") }

precise-weight = Gewicht: { NUMBER($kg, useGrouping: "false", minimumFractionDigits: 2, maximumFractionDigits: 2) } kg

# @param count: I64
credit-points = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] { NUMBER($count, minimumFractionDigits: 2) } Bonuspunkt
   *[other] { NUMBER($count, minimumFractionDigits: 2) } Bonuspunkte
}

base-fee-notice = Standardlimit: { NUMBER(1234.5, minimumFractionDigits: 2) }

# --- L3 DATETIME(...) formatting ---

scheduled-payout = Auszahlung geplant: { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") }

statement-date = Abrechnungsdatum: { DATETIME($date, weekday: "short", year: "numeric", month: "long", day: "numeric") }

# --- Transitive message ref ---

invoice-summary = Rechnung für { $customer } — { invoice-total }

# Note: `audit-receipt` is intentionally omitted in `de` so `AppLocale.De.auditReceipt(...)`
# falls back to the `en` template while still forwarding `"de"` as `locale` to `L10nFormatter`.
