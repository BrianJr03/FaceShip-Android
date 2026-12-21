package jr.brian.faceship.settings

import androidx.compose.runtime.Immutable
import jr.brian.faceship.drivers.DriverPackageException
import jr.brian.faceship.drivers.DriverPackageProblem

/** Where the last "Import driver" stands; shown under that row. */
@Immutable
sealed interface DriverImport {
    data object Importing : DriverImport

    /** [name] was imported (or was already there) and is now the driver in use. */
    data class InUse(val name: String) : DriverImport

    /** Why the zip wasn't used; null [problem] when the file couldn't be read at all. */
    data class Failed(val problem: DriverPackageProblem?) : DriverImport

    companion object {
        fun failed(error: Throwable): Failed = Failed((error as? DriverPackageException)?.problem)
    }
}
