-brand = CleverPay
    .gender = neuter

# --- Pure L1/L2 messages (zero L10nFormatter overhead) ---

app-title = { -brand }

brand-settings = Settings for { -brand }

brand-ready = { -brand } is ready.

service-status =
    .ready = Ready

service-banner = { -brand }: { service-status.ready }

# --- Plural selectors with zero L10nFormatter overhead ---

# @param count: Decimal
plain-unit-selector = { $count ->
    [one] Single unit
   *[other] Multiple or fractional units
}

# @param count: I64
fixed-scale-selector = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] Singular fixed unit
   *[other] Plural fixed units
}

# --- L3 NUMBER(...) formatting ---

invoice-total = Total due: { NUMBER($amount, style: "currency", currency: "USD", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

settlement-amount = Settlement: { NUMBER($amount, style: "currency", currency: "USD", currencyDisplay: "code", minimumFractionDigits: 2) }

discount-rate = Discount: { NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }

# @param id: U64
reference-code = Order #{ NUMBER($id, useGrouping: "false") }

precise-weight = Weight: { NUMBER($kg, useGrouping: "false", minimumFractionDigits: 2, maximumFractionDigits: 2) } kg

# @param count: I64
credit-points = { NUMBER($count, minimumFractionDigits: 2) ->
    [one] { NUMBER($count, minimumFractionDigits: 2) } credit point
   *[other] { NUMBER($count, minimumFractionDigits: 2) } credit points
}

base-fee-notice = Standard cap: { NUMBER(1234.5, minimumFractionDigits: 2) }

# --- L3 DATETIME(...) formatting ---

scheduled-payout = Payout scheduled: { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "true") }

statement-date = Statement date: { DATETIME($date, weekday: "short", year: "numeric", month: "long", day: "numeric") }

# --- Transitive message ref & fallback locale propagation ---

invoice-summary = Invoice for { $customer } — { invoice-total }

audit-receipt = Audit receipt: { NUMBER($amount, style: "currency", currency: "EUR", minimumFractionDigits: 2) } on { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") }
