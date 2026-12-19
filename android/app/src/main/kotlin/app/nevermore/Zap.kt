package app.nevermore

import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.nm_mobile.Wallet

/** Connect a wallet: paste its Nostr Wallet Connect string. */
@Composable
fun WalletConnect(done: (Wallet) -> Unit) {
    val session = LocalSession.current
    var uri by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    // The string can spend from your wallet.
    KeptPrivate()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            "Zaps are paid by a wallet you connect. In your wallet, make a connection for Nevermore (Nostr Wallet Connect) with a spending limit, and paste its string here. It's kept in this phone's secure storage.",
            color = Skin.muted, style = MaterialTheme.typography.bodySmall,
        )
        OutlinedTextField(
            uri, { uri = it.trim() }, Modifier.fillMaxWidth(),
            label = { Text("nostr+walletconnect://…") }, singleLine = true, enabled = !busy,
            // It can spend: don't leave it readable on screen, or in the keyboard's memory.
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                keyboardType = androidx.compose.ui.text.input.KeyboardType.Password, autoCorrectEnabled = false,
            ),
        )
        if (error.isNotEmpty()) Text(error, color = Skin.danger, style = MaterialTheme.typography.labelMedium)
        TextButton(enabled = !busy && uri.isNotEmpty(), onClick = {
            busy = true
            error = ""
            session.scope.launch {
                try {
                    done(session.core.connectWallet(uri))
                } catch (e: Exception) {
                    error = e.said("The wallet didn't answer")
                }
                busy = false
            }
        }) { Text(if (busy) "Checking the wallet…" else "Connect wallet") }
    }
}

/** Zap someone, optionally for one of their notes. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ZapDialog(pubkey: String, name: String, note: String?, close: () -> Unit, zapped: () -> Unit = {}) {
    val session = LocalSession.current
    val context = LocalContext.current
    var wallet by remember { mutableStateOf<Wallet?>(null) }
    var amount by remember { mutableStateOf("21") }
    var message by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    // A reason to think twice; zapping anyway takes a second tap.
    var warning by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { wallet = session.core.wallet() }
    val sats = amount.toULongOrNull() ?: 0uL

    AlertDialog(
        onDismissRequest = { if (!busy) close() },
        title = { Text("Zap $name") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                val w = wallet
                when {
                    w == null -> Text("Checking your wallet…", color = Skin.muted)
                    !w.connected -> WalletConnect { wallet = it }
                    else -> {
                        w.balanceSats?.let { Text("Wallet balance: $it sats", color = Skin.muted, style = MaterialTheme.typography.labelMedium) }
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            for (preset in listOf("21", "100", "500", "1000", "5000")) {
                                val on = amount == preset
                                Text(
                                    preset,
                                    Modifier.border(1.dp, if (on) Skin.accent else Skin.line).clickable(enabled = !busy) { amount = preset; warning = "" }.padding(horizontal = 12.dp, vertical = 8.dp),
                                    color = if (on) Skin.text else Skin.muted,
                                )
                            }
                        }
                        OutlinedTextField(
                            amount, { amount = it.filter(Char::isDigit).take(9); warning = "" }, Modifier.fillMaxWidth(),
                            label = { Text("Sats") }, singleLine = true, enabled = !busy,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        )
                        OutlinedTextField(message, { message = it.take(280) }, Modifier.fillMaxWidth(), label = { Text("Message (optional, public)") }, enabled = !busy, keyboardOptions = Prose)
                        if (warning.isNotEmpty()) Text(warning, color = Skin.danger, style = MaterialTheme.typography.labelMedium)
                        if (error.isNotEmpty()) Text(error, color = Skin.danger, style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
        },
        confirmButton = {
            if (wallet?.connected == true) {
                TextButton(enabled = !busy && sats > 0uL, onClick = {
                    busy = true
                    error = ""
                    session.scope.launch {
                        try {
                            val reason = if (warning.isEmpty()) session.core.zapWarning(pubkey, note, sats) else null
                            if (reason != null) {
                                warning = reason
                            } else {
                                val paid = session.core.zap(pubkey, note, sats, message.trim())
                                context.say("Zapped $paid sats")
                                zapped()
                                close()
                            }
                        } catch (e: Exception) {
                            error = e.said("The zap didn't go through")
                        }
                        busy = false
                    }
                }) { Text(if (busy) "Zapping…" else if (warning.isNotEmpty()) "Zap anyway" else "Zap $sats sats") }
            }
        },
        dismissButton = { TextButton(enabled = !busy, onClick = close) { Text("Cancel") } },
    )
}
