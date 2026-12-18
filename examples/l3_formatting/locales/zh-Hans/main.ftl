-brand = CleverPay 支付服务
    .gender = neuter

# --- Pure L1/L2 messages (zero L10nFormatter overhead) ---

app-title = { -brand }

brand-settings = { -brand }设置

brand-ready = { -brand }已就绪。

service-status =
    .ready = 已就绪

service-banner = { -brand }：{ service-status.ready }

# --- Plural selectors with zero L10nFormatter overhead ---

# @param count: Decimal
plain-unit-selector = { $count ->
   *[other] 计量单位
}

# @param count: I64
fixed-scale-selector = { NUMBER($count, minimumFractionDigits: 2) ->
   *[other] 固定精度单位
}

# --- L3 NUMBER(...) formatting ---

invoice-total = 应付总额：{ NUMBER($amount, style: "currency", currency: "CNY", currencyDisplay: "symbol", minimumFractionDigits: 2, maximumFractionDigits: 2) }

settlement-amount = 结算金额：{ NUMBER($amount, style: "currency", currency: "CNY", currencyDisplay: "code", minimumFractionDigits: 2) }

discount-rate = 折扣率：{ NUMBER($ratio, style: "percent", maximumFractionDigits: 1) }

# @param id: U64
reference-code = 订单号 #{ NUMBER($id, useGrouping: "false") }

precise-weight = 重量：{ NUMBER($kg, useGrouping: "false", minimumFractionDigits: 2, maximumFractionDigits: 2) } 千克

# @param count: I64
credit-points = { NUMBER($count, minimumFractionDigits: 2) } 积分

base-fee-notice = 标准额度：{ NUMBER(1234.5, minimumFractionDigits: 2) }

# --- L3 DATETIME(...) formatting ---

scheduled-payout = 预计付款时间：{ DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") }

statement-date = 账单日期：{ DATETIME($date, weekday: "short", year: "numeric", month: "long", day: "numeric") }

# --- Transitive message ref & audit receipt ---

invoice-summary = { $customer } 的账单 — { invoice-total }

audit-receipt = 审计回执：{ NUMBER($amount, style: "currency", currency: "EUR", minimumFractionDigits: 2) }，时间 { DATETIME($at, dateStyle: "medium", timeStyle: "short", hour12: "false") }
