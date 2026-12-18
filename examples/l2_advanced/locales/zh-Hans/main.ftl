# Simplified Chinese (zh-Hans) locale for examples/l2_advanced

-brand = CleverSync 同步服务
    .gender = neuter

brand-default = { -brand }
install-prompt = 立即安装 { -brand(case: "accusative") }
settings-title = { -brand(case: "genitive") }设置
running-notice = 正在 { -brand(case: "prepositional") }中运行

brand-ready = { -brand.gender ->
    [masculine] { -brand }已就绪（阳）。
    [feminine] { -brand }已就绪（阴）。
   *[neuter] { -brand }已准备就绪。
}

sync-status =
    .ready = 已就绪
    .pending = { $count ->
        [0] 没有待同步更改
       *[other] { $count } 项待同步更改
    }

sync-banner = { -brand }：{ sync-status.ready }
sync-alias = { sync-status.ready }
user-sync-summary = { $user } 当前有 { sync-status.pending }。

shared-photos = { $gender ->
    [female] { $count ->
        [0] { $user } 尚未分享任何照片。
       *[other] { $user } 分享了她的 { $count } 张照片。
    }
    [male] { $count ->
        [0] { $user } 尚未分享任何照片。
       *[other] { $user } 分享了他的 { $count } 张照片。
    }
   *[other] { $count ->
        [0] { $user } 尚未分享任何照片。
       *[other] { $user } 分享了 { $count } 张照片。
    }
}
