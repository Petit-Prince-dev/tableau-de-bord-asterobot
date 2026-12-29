package fr.tableaudebord.publicapp;

import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

/**
 * L'activité du tableau de bord : celle d'Android qui charge la bibliothèque Rust, à deux détails près.
 *
 * Quand Android la détruit (appli balayée des applis récentes), NativeActivity attend que la boucle Rust se termine,
 * et celle d'eframe ne se termine jamais : le fil principal reste bloqué, Android déclare l'appli figée et elle ne se
 * rouvre plus. Je termine donc le processus de l'interface à ce moment-là ; le service de veille des MP vit dans son
 * propre processus et continue.
 *
 * Le retour d'Android (geste depuis le bord, ou bouton) n'arrive pas jusqu'à l'interface : egui ne connaît pas cette
 * touche. Je le compte ici ; l'interface relit le compte à chaque image et remonte d'un cran.
 */
public class Principale extends NativeActivity {
    /** Les retours pas encore traités par l'interface. */
    public static volatile int retours = 0;

    @Override
    protected void onCreate(Bundle etat) {
        super.onCreate(etat);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, new OnBackInvokedCallback() {
                        @Override
                        public void onBackInvoked() {
                            retours++;
                        }
                    });
        }
    }

    @Override
    protected void onDestroy() {
        // Le manifeste déclare tous les changements de configuration : une destruction est toujours la fin.
        android.os.Process.killProcess(android.os.Process.myPid());
        super.onDestroy();
    }
}
