package fr.lulu.unison.playback

import android.net.Uri
import android.os.Looper
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.session.Cmd
import fr.lulu.unison.youtube.YtParser
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/**
 * Ce que la notification et l'écran verrouillé montrent pendant qu'on pilote un autre appareil : son titre en cours,
 * son état, et des boutons qui lui sont envoyés. Rien ne se joue ici, c'est un simple reflet de [snapshot].
 */
@UnstableApi
class RemoteControlPlayer(
    private val snapshot: StateFlow<SessionSnapshot>,
    scope: CoroutineScope,
    private val send: (Cmd) -> Unit,
    private val now: () -> Long = System::currentTimeMillis,
) : SimpleBasePlayer(Looper.getMainLooper()) {

    init {
        scope.launch { snapshot.collect { invalidateState() } }
    }

    override fun getState(): State {
        val s = snapshot.value
        val current = s.anchor.item
            ?: return State.Builder().setAvailableCommands(Player.Commands.EMPTY).build()
        val previous = s.history.lastOrNull()
        val next = s.queue.firstOrNull()
        val items = listOfNotNull(previous, current, next).map(::data)
        val position = s.anchor.positionAt(now()).coerceAtLeast(0)
        val commands = Player.Commands.Builder().addAll(
            Player.COMMAND_PLAY_PAUSE,
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
            Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
            Player.COMMAND_GET_METADATA,
            Player.COMMAND_GET_TIMELINE,
            // Précédent est toujours possible : sans titre avant, il relance le titre en cours.
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        ).apply {
            if (next != null) addAll(Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
        }.build()
        return State.Builder()
            .setAvailableCommands(commands)
            .setPlaylist(items)
            .setCurrentMediaItemIndex(if (previous != null) 1 else 0)
            .setPlaybackState(Player.STATE_READY)
            .setPlayWhenReady(s.anchor.playing, Player.PLAY_WHEN_READY_CHANGE_REASON_REMOTE)
            .setContentPositionMs(
                if (s.anchor.playing) PositionSupplier.getExtrapolating(position, 1f) else PositionSupplier.getConstant(position),
            )
            .build()
    }

    private fun data(item: QueueItem): MediaItemData {
        val t = item.track
        val meta = MediaMetadata.Builder()
            .setTitle(t.title)
            .setArtist(t.artist)
            .setAlbumTitle(t.album.ifBlank { null })
            .setArtworkUri(t.cover.takeIf { it.isNotBlank() }?.let { Uri.parse(YtParser.resize(it, 544)) })
            .build()
        return MediaItemData.Builder(item.uid)
            .setMediaItem(MediaItem.Builder().setMediaId(item.uid).setMediaMetadata(meta).build())
            .setDurationUs(if (t.durationMs > 0) t.durationMs * 1000 else C.TIME_UNSET)
            .setIsSeekable(true)
            .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        send(if (playWhenReady) Cmd.Resume else Cmd.Pause)
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> send(Cmd.Skip)
            Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> send(Cmd.Previous)
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM ->
                if (positionMs != C.TIME_UNSET) send(Cmd.Seek(positionMs.coerceAtLeast(0)))
        }
        return Futures.immediateVoidFuture()
    }
}
