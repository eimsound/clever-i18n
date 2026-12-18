-brand = كليفر لانغ

app-tagline = { -brand } — لغة أنظمة قابلة للتحقق
welcome = مرحباً بك في { -brand }، { $name }!

login-btn =
    .label = تسجيل الدخول
    .placeholder = أدخل بريدك الإلكتروني
    .tooltip = سجّل الدخول إلى حسابك

items-count = { $count ->
    [zero] لا توجد عناصر
    [one] عنصر واحد
    [two] عنصران
    [few] { $count } عناصر
    [many] { $count } عنصراً
   *[other] { $count } عنصر
}

place-rank = المركز { $rank }

user-role-badge = { $role ->
    [admin] مدير
    [editor] محرر
   *[guest] ضيف
}
