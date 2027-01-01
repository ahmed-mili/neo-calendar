package com.ahmed.neocalendar.nativeapp

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import java.io.File

/**
 * Pose de la mise à jour SANS appui, Android 12 et plus.
 *
 * Une app qui a l'autorisation « installer des applis inconnues » peut se mettre à jour elle-même sans confirmation
 * (`USER_ACTION_NOT_REQUIRED`), si l'APK posé vise une API assez récente pour la version d'Android du téléphone. Le
 * système peut toujours en décider autrement : il renvoie alors `STATUS_PENDING_USER_ACTION`, et la pastille
 * « Mettre à jour » reste le chemin, comme avant.
 *
 * La pose tue le processus : elle n'est lancée que quand l'app n'est plus à l'écran (voir [NativeUpdates.onHidden]).
 * Les récepteurs `MY_PACKAGE_REPLACED` réarment ensuite rappels et synchronisation.
 */
object SelfInstaller {
    private const val TAG = "NeoCalendarUpdate"

    /** Vrai quand une pose a échoué ou exige une confirmation : on ne réessaie plus en silence, la pastille suffit. */
    @Volatile
    var needsUserAction = false
        private set

    fun supported(): Boolean = Build.VERSION.SDK_INT >= 31

    /** Écrit l'APK (déjà vérifié par `AppUpdater`) dans une session et la valide. À appeler hors du fil principal. */
    fun install(context: Context, apk: File): Boolean {
        if (!supported() || needsUserAction || !apk.isFile) return false
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(context.packageName)
            setSize(apk.length())
            setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        var sessionId = -1
        return try {
            sessionId = installer.createSession(params)
            installer.openSession(sessionId).use { session ->
                session.openWrite("base.apk", 0, apk.length()).use { out ->
                    apk.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                // Mutable : le système remplit le statut dans les extras de l'intention.
                val status = PendingIntent.getBroadcast(
                    context,
                    sessionId,
                    Intent(context, SelfInstallReceiver::class.java).setPackage(context.packageName),
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                )
                session.commit(status.intentSender)
            }
            Log.i(TAG, "Silent update committed (session $sessionId)")
            true
        } catch (error: Exception) {
            Log.w(TAG, "Silent update failed to start", error)
            if (sessionId >= 0) runCatching { installer.abandonSession(sessionId) }
            needsUserAction = true
            false
        }
    }

    internal fun onStatus(status: Int, message: String?) {
        when (status) {
            PackageInstaller.STATUS_SUCCESS -> Log.i(TAG, "Silent update installed")
            // Le système veut une confirmation : on ne l'impose pas depuis l'arrière-plan, la pastille la proposera.
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                Log.i(TAG, "Silent update needs user action; falling back to the update pill")
                needsUserAction = true
            }
            else -> {
                Log.w(TAG, "Silent update failed: status $status, $message")
                needsUserAction = true
            }
        }
    }
}

/** Reçoit le résultat de la session de [SelfInstaller]. */
class SelfInstallReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        SelfInstaller.onStatus(
            intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE),
            intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE),
        )
    }
}
