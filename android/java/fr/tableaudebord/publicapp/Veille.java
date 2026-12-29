package fr.tableaudebord.publicapp;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.time.Instant;

/**
 * Veille des messages privés, appli fermée ou en arrière-plan : toutes les 5 secondes, je lis les alarmes
 * d'Asterobot (/api/alarms) et chaque MP ou message de modérateur arrivé depuis la dernière lecture devient une
 * notification. Le tableau de bord me lance avec l'adresse d'Asterobot et le nom du bot.
 *
 * Android exige une notification pour un service qui tourne en arrière-plan, et remonte son canal en importance
 * basse même créé bloqué : seul l'utilisateur peut le désactiver (réglages des notifications de l'appli, « Veille des
 * MP »). Le service continue alors sans rien afficher.
 */
public class Veille extends Service {
    /** Le canal de la notification du service. */
    static final String CANAL_VEILLE = "veille-cachee";
    /** Le premier canal de cette notification, en importance minimale : je le supprime. */
    static final String ANCIEN_CANAL_VEILLE = "veille";
    static final String CANAL_MP = "mp";
    static final int NOTIF_VEILLE = 1;

    private Thread fil;
    private volatile boolean actif;

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        SharedPreferences prefs = getSharedPreferences("veille", MODE_PRIVATE);
        if (intent != null && intent.hasExtra("url")) {
            String url = intent.getStringExtra("url");
            String bot = intent.getStringExtra("bot");
            if (!url.equals(prefs.getString("url", "")) || !bot.equals(prefs.getString("bot", ""))) {
                // Un autre Asterobot ou un autre bot : je repars de ses alarmes actuelles, sans les notifier.
                prefs.edit().putString("url", url).putString("bot", bot).putLong("vu", 0).apply();
            }
        }
        canaux();
        Notification n = new Notification.Builder(this, CANAL_VEILLE)
                .setSmallIcon(icone())
                .setContentTitle("Je surveille tes MP")
                .setContentText("Une notification arrive à chaque message privé.")
                .setContentIntent(ouvrirAppli())
                .setOngoing(true)
                .build();
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIF_VEILLE, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        } else {
            startForeground(NOTIF_VEILLE, n);
        }
        if (fil == null || !fil.isAlive()) {
            actif = true;
            fil = new Thread(new Runnable() {
                @Override
                public void run() {
                    boucle();
                }
            }, "veille-mp");
            fil.start();
        }
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        actif = false;
        super.onDestroy();
    }

    private void canaux() {
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.deleteNotificationChannel(ANCIEN_CANAL_VEILLE);
        NotificationChannel veille = new NotificationChannel(CANAL_VEILLE, "Veille des MP", NotificationManager.IMPORTANCE_MIN);
        veille.setShowBadge(false);
        nm.createNotificationChannel(veille);
        NotificationChannel mp = new NotificationChannel(CANAL_MP, "Messages privés", NotificationManager.IMPORTANCE_HIGH);
        nm.createNotificationChannel(mp);
    }

    private int icone() {
        int id = getResources().getIdentifier("ic_notif", "drawable", getPackageName());
        return id != 0 ? id : getApplicationInfo().icon;
    }

    private PendingIntent ouvrirAppli() {
        Intent ouvrir = getPackageManager().getLaunchIntentForPackage(getPackageName());
        return PendingIntent.getActivity(this, 0, ouvrir, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private void boucle() {
        while (actif) {
            try {
                lire();
            } catch (Exception e) {
                // Asterobot injoignable ou réponse illisible : je réessaie au tour suivant.
            }
            try {
                Thread.sleep(5000);
            } catch (InterruptedException e) {
                return;
            }
        }
    }

    private void lire() throws Exception {
        SharedPreferences prefs = getSharedPreferences("veille", MODE_PRIVATE);
        String base = prefs.getString("url", "");
        String bot = prefs.getString("bot", "");
        if (base.isEmpty()) {
            return;
        }
        while (base.endsWith("/")) {
            base = base.substring(0, base.length() - 1);
        }
        HttpURLConnection c = (HttpURLConnection) new URL(base + "/api/alarms").openConnection();
        c.setInstanceFollowRedirects(false);
        c.setConnectTimeout(10000);
        c.setReadTimeout(10000);
        String corps;
        try (InputStream in = c.getInputStream()) {
            ByteArrayOutputStream tout = new ByteArrayOutputStream();
            byte[] b = new byte[8192];
            for (int n; (n = in.read(b)) > 0; ) {
                tout.write(b, 0, n);
            }
            corps = tout.toString("UTF-8");
        } finally {
            c.disconnect();
        }
        JSONArray recentes = new JSONObject(corps).optJSONArray("recent");
        if (recentes == null) {
            return;
        }
        long vu = prefs.getLong("vu", 0);
        long plusRecent = vu;
        for (int i = 0; i < recentes.length(); i++) {
            JSONObject ev = recentes.getJSONObject(i).optJSONObject("event");
            if (ev == null || !bot.equalsIgnoreCase(ev.optString("bot"))) {
                continue;
            }
            String nom = ev.optString("name");
            boolean staff = nom.equals("staff");
            if (!staff && !nom.equals("whisper")) {
                continue;
            }
            long quand = Instant.parse(ev.optString("at")).toEpochMilli();
            if (quand <= vu) {
                continue;
            }
            plusRecent = Math.max(plusRecent, quand);
            // Premier passage : les alarmes déjà là sont anciennes, je ne les notifie pas.
            if (vu == 0) {
                continue;
            }
            JSONObject champs = ev.optJSONObject("fields");
            String qui = champs == null ? "" : champs.optString("sender", champs.optString("who", ""));
            String texte = champs == null ? "" : champs.optString("text", "");
            notifier(quand, staff ? "Modérateur" + (qui.isEmpty() ? "" : " : " + qui) : "MP de " + qui, texte);
        }
        if (plusRecent != vu || vu == 0) {
            prefs.edit().putLong("vu", plusRecent == 0 ? 1 : plusRecent).apply();
        }
    }

    private void notifier(long quand, String titre, String texte) {
        Notification n = new Notification.Builder(this, CANAL_MP)
                .setSmallIcon(icone())
                .setContentTitle(titre)
                .setContentText(texte)
                .setStyle(new Notification.BigTextStyle().bigText(texte))
                .setWhen(quand)
                .setShowWhen(true)
                .setCategory(Notification.CATEGORY_MESSAGE)
                .setContentIntent(ouvrirAppli())
                .setAutoCancel(true)
                .build();
        getSystemService(NotificationManager.class).notify((int) (quand % 1000000000L) + 10, n);
    }
}
