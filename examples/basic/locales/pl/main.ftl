-brand = CleverLang

app-tagline = { -brand } — weryfikowalny język systemowy
welcome = Witaj w { -brand }, { $name }!

login-btn =
    .label = Zaloguj się
    .placeholder = Wpisz adres e-mail
    .tooltip = Zaloguj się na swoje konto

items-count = { $count ->
    [0] Brak elementów
    [one] { $count } element
    [few] { $count } elementy
    [many] { $count } elementów
   *[other] { $count } elementu
}

place-rank = { $rank }. miejsce

user-role-badge = { $role ->
    [admin] Administrator
    [editor] Redaktor
   *[guest] Gość
}
