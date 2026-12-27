package com.giuliano.homepulse.wear

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import com.giuliano.homepulse.wear.ui.HomePulseWearApp
import com.giuliano.homepulse.wear.ui.theme.HomePulseWearTheme

class MainActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            HomePulseWearTheme {
                HomePulseWearApp()
            }
        }
    }
}
