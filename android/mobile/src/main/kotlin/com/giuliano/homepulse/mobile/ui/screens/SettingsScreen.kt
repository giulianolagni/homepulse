package com.giuliano.homepulse.mobile.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.giuliano.homepulse.mobile.R
import com.giuliano.homepulse.mobile.ui.UiState
import com.giuliano.homepulse.mobile.ui.theme.HpColors

@Composable
fun SettingsScreen(
    state: UiState,
    onServerUrlChange: (String) -> Unit,
    onReadTokenChange: (String) -> Unit,
    onActionTokenChange: (String) -> Unit,
    onSave: () -> Unit,
    onTest: () -> Unit,
    onFillMock: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.nav_settings), style = MaterialTheme.typography.titleLarge)
        if (!state.settingsPersistent) {
            Text(stringResource(R.string.settings_not_persistent), color = HpColors.Amber)
        }
        OutlinedTextField(
            value = state.serverUrl,
            onValueChange = onServerUrlChange,
            label = { Text(stringResource(R.string.settings_server_url)) },
            placeholder = { Text(stringResource(R.string.settings_server_url_hint)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
            modifier = Modifier.fillMaxWidth(),
        )
        TokenField(state.readToken, onReadTokenChange, stringResource(R.string.settings_read_token))
        TokenField(state.actionToken, onActionTokenChange, stringResource(R.string.settings_action_token))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = onSave) { Text(stringResource(R.string.settings_save)) }
            OutlinedButton(onClick = onTest, enabled = !state.isTesting) {
                Text(
                    stringResource(
                        if (state.isTesting) R.string.settings_testing else R.string.settings_test,
                    ),
                )
            }
        }
        state.testResult?.let { Text(it) }
        OutlinedButton(onClick = onFillMock) { Text(stringResource(R.string.settings_fill_mock)) }
        SectionCard(stringResource(R.string.settings_mock_title)) {
            Text(stringResource(R.string.settings_mock_instructions))
            SelectionContainer {
                Text(stringResource(R.string.settings_mock_command), fontFamily = FontFamily.Monospace)
            }
            Text(
                stringResource(R.string.settings_mock_tokens),
                style = MaterialTheme.typography.bodySmall,
            )
        }
        Text(
            stringResource(R.string.settings_privacy),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun TokenField(value: String, onValueChange: (String) -> Unit, label: String) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
        modifier = Modifier.fillMaxWidth(),
    )
}
