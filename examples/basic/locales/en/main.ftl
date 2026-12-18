-brand = CleverLang

app-tagline = { -brand } — Verified Systems Language
welcome = Welcome to { -brand }, { $name }!

login-btn =
    .label = Sign in
    .placeholder = Enter your email
    .tooltip = Sign in to your account

items-count = { $count ->
    [0] No items
    [one] One item
   *[other] { $count } items
}

# @plural ordinal
place-rank = { $rank ->
    [one] { $rank }st place
    [two] { $rank }nd place
    [few] { $rank }rd place
   *[other] { $rank }th place
}

user-role-badge = { $role ->
    [admin] Administrator
    [editor] Editor
   *[guest] Guest
}

support-contact = Support: support@cleverlang.org
