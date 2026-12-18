-brand = CleverLang

app-tagline = { -brand } — 可驗證的系統程式語言
welcome = 歡迎使用 { -brand }，{ $name }！

# `.tooltip`, `place-rank`, and `support-contact` are intentionally omitted
# to demonstrate static compile-time fallback (`zh-Hant-TW -> zh-Hans -> en`).
login-btn =
    .label = 登入
    .placeholder = 請輸入電子郵件

items-count = { $count ->
    [0] 沒有項目
   *[other] { $count } 個項目
}

user-role-badge = { $role ->
    [admin] 管理員
    [editor] 編輯
   *[guest] 訪客
}
