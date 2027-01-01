package com.ahmed.neocalendar.nativeapp

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ahmed.neocalendar.AppUpdater
import java.util.concurrent.Executors

/**
 * La mise à jour intégrée (`AppUpdater`, resté en Java) vue de Compose : la version prête, la progression
 * du téléchargement, et le résultat d'une recherche demandée à la main. L'updater cherche et descend tout
 * seul ; sur Android 12 et plus, la version prête se pose aussi toute seule une fois l'app quittée
 * ([SelfInstaller]). La pastille reste le geste quand le système exige une confirmation.
 */
class NativeUpdates(private val activity: Activity) {
    /** La version descendue et vérifiée, « » s'il n'y en a pas. */
    var pending by mutableStateOf(AppUpdater.pendingVersion())
        private set

    /** 0..100 pendant le téléchargement, -1 si la taille est inconnue, null sinon. */
    var percent by mutableStateOf<Int?>(null)
        private set

    /** Ce que la dernière recherche manuelle a trouvé, null avant la première. */
    var checkResult by mutableStateOf<String?>(null)
        private set

    /**
     * Une version attend, mais Android interdit à Neo Calendar de la poser (« installer des applis inconnues »
     * jamais donné, ou retiré). Une fenêtre centrée le dit et ouvre le bon réglage (Ahmed : « c'est important, ça
     * doit bien être mis en avant ») : sans elle, la mise à jour restait bloquée sans que personne ne sache pourquoi.
     */
    var needsInstallPermission by mutableStateOf(false)
        private set

    /** « Plus tard » : la fenêtre ne revient qu'au prochain lancement ; la pastille du tiroir reste. */
    var permissionDialogPostponed by mutableStateOf(false)
        private set

    fun postponePermissionDialog() {
        permissionDialogPostponed = true
    }

    private val io = Executors.newFixedThreadPool(2)
    private val updater = AppUpdater(activity, io).also { updater ->
        updater.setOnUpdateFound {
            pending = AppUpdater.pendingVersion()
            refreshPermission()
            // Descendue pendant que l'app était cachée : elle peut se poser maintenant.
            if (hidden) scheduleSilentInstall()
        }
        updater.setOnProgress { value -> percent = if (value == -2) null else value }
    }

    private val main = Handler(Looper.getMainLooper())
    private var hidden = false
    private val silentInstall = Runnable {
        val apk = updater.readyApk() ?: return@Runnable
        if (!hidden || !canInstall()) return@Runnable
        io.execute { SelfInstaller.install(activity.applicationContext, apk) }
    }

    fun checkOnLaunch() = updater.checkOnLaunch()

    fun onResume() {
        updater.resumePendingInstall()
        updater.checkOnResume()
        refreshPermission()
    }

    /**
     * L'app revient à l'écran : une pose prévue est annulée, elle fermerait l'app sous les doigts.
     *
     * Si la pose sans appui a été refusée pendant l'absence (Xiaomi : `STATUS_PENDING_USER_ACTION`), la confirmation
     * du système s'ouvre d'elle-même, une fois par version : sans ça, la mise à jour attendait qu'on trouve la pastille
     * du tiroir. Refusée, elle ne revient pas ; la pastille reste.
     */
    fun onVisible() {
        hidden = false
        main.removeCallbacks(silentInstall)
        val version = AppUpdater.pendingVersion()
        if (SelfInstaller.needsUserAction && version.isNotEmpty() && version != confirmationShownFor && updater.readyApk() != null) {
            confirmationShownFor = version
            // Après le rendu de l'écran, pas pendant onStart.
            main.post { updater.installReady() }
        }
    }

    /** L'app n'est plus à l'écran : la version prête se pose dans [QUIET_MS], si l'app n'est pas revenue d'ici là. */
    fun onHidden() {
        hidden = true
        scheduleSilentInstall()
    }

    private fun scheduleSilentInstall() {
        if (!SelfInstaller.supported() || SelfInstaller.needsUserAction) return
        if (updater.readyApk() == null) return
        main.removeCallbacks(silentInstall)
        main.postDelayed(silentInstall, QUIET_MS)
    }

    fun install() = updater.installReady()

    fun retry() = updater.retryLastDownload()

    fun check() {
        checkResult = "checking"
        updater.checkNow { checkResult = it }
    }

    /** Efface le résultat affiché (il ne reste à l'écran que quelques secondes). */
    fun clearCheck() {
        if (checkResult != "checking") checkResult = null
    }

    /** Le réglage « Installer des applis inconnues » de Neo Calendar ; au retour, [onResume] relit l'état. */
    fun openInstallPermission() {
        val own = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + activity.packageName))
        try {
            activity.startActivity(own)
        } catch (e: ActivityNotFoundException) {
            activity.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + activity.packageName)))
        }
    }

    private fun canInstall(): Boolean =
        Build.VERSION.SDK_INT < 26 || activity.packageManager.canRequestPackageInstalls()

    private fun refreshPermission() {
        needsInstallPermission = pending.isNotEmpty() && !canInstall()
    }

    fun shutdown() {
        main.removeCallbacks(silentInstall)
        io.shutdownNow()
    }

    private companion object {
        /** La version dont la confirmation a déjà été ouverte d'office : statique, une rotation ne la rejoue pas. */
        @Volatile
        var confirmationShownFor = ""

        /** Le temps qu'un aller-retour vers une autre app reste un aller-retour, et qu'une écriture en cours se termine. */
        const val QUIET_MS = 10_000L
    }
}
