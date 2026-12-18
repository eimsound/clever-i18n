-brand = CleverLang

app-tagline = { -brand } — 可验证的系统编程语言
welcome = 欢迎使用 { -brand }，{ $name }！

login-btn =
    .label = 登录
    .placeholder = 请输入邮箱
    .tooltip = 登录您的账号

items-count = { $count ->
    [0] 没有项目
   *[other] { $count } 个项目
}

place-rank = 第 { $rank } 名

user-role-badge = { $role ->
    [admin] 管理员
    [editor] 编辑
   *[guest] 访客
}
