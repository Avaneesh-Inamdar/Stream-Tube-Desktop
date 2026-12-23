package com.streamtube.app

import com.streamtube.app.data.account.MemorySecureStore

internal fun watchLaterStore(withTv: Boolean = false) = MemorySecureStore().apply {
    val web = """{"cookies":{},"account":{"name":"Alex"}}"""
    val tv = """{"accessToken":"token","refreshToken":"refresh","expiresAt":9223372036854775807,"account":{"name":"Alex"}}"""
    write(if (withTv) """{"web":$web,"tv":$tv}""" else """{"web":$web}""")
}
