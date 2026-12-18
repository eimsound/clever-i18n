-brand = CleverLang

app-tagline = { -brand } — верифицируемый системный язык
welcome = Добро пожаловать в { -brand }, { $name }!

login-btn =
    .label = Войти
    .placeholder = Введите электронную почту
    .tooltip = Войдите в свою учётную запись

items-count = { $count ->
    [0] Нет элементов
    [one] { $count } элемент
    [few] { $count } элемента
    [many] { $count } элементов
   *[other] { $count } элемента
}

place-rank = { $rank }-е место

user-role-badge = { $role ->
    [admin] Администратор
    [editor] Редактор
   *[guest] Гость
}
