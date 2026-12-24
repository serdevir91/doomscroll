package com.erdevirlabs.doomscroll

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClient.BillingResponseCode
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import com.google.android.play.core.review.ReviewManagerFactory

/**
 * Google Play build: "Supporter", bought once, adds profile colours and a badge. The
 * feed and every other feature stay free. The purchase is stored on the phone, so it
 * also counts offline; an answer from Play without it (a refund) removes it.
 */
class Shop(private val act: Activity, private val say: (String) -> Unit, private val changed: () -> Unit) : PurchasesUpdatedListener {
    private val store = act.getSharedPreferences("shop", Context.MODE_PRIVATE)
    private var details: ProductDetails? = null
    private val client = BillingClient.newBuilder(act).setListener(this).enableAutoServiceReconnection()
        .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build()).build()

    val open = true
    val owned get() = store.getBoolean(PRODUCT, false)
    var price: String? = null; private set

    init { connect { if (it) { query {}; restore(false) } } }

    private fun ui(f: () -> Unit) = act.runOnUiThread { if (!act.isFinishing) f() }

    private fun own(on: Boolean) {
        if (on == owned) return
        store.edit().putBoolean(PRODUCT, on).apply()
        ui(changed)
    }

    private fun connect(then: (Boolean) -> Unit) {
        if (client.isReady) return then(true)
        client.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(r: BillingResult) = then(r.responseCode == BillingResponseCode.OK)
            override fun onBillingServiceDisconnected() {}
        })
    }

    private fun query(then: () -> Unit) {
        val product = QueryProductDetailsParams.Product.newBuilder().setProductId(PRODUCT).setProductType(BillingClient.ProductType.INAPP).build()
        client.queryProductDetailsAsync(QueryProductDetailsParams.newBuilder().setProductList(listOf(product)).build()) { r, found ->
            if (r.responseCode == BillingResponseCode.OK) {
                details = found.productDetailsList.firstOrNull()
                price = details?.oneTimePurchaseOfferDetails?.formattedPrice
            }
            ui { changed(); then() }
        }
    }

    fun buy() {
        val d = details ?: return connect { ok ->
            if (!ok) ui { say(OFFLINE) } else query { if (details == null) say(OFFLINE) else buy() }
        }
        val product = BillingFlowParams.ProductDetailsParams.newBuilder().setProductDetails(d).build()
        client.launchBillingFlow(act, BillingFlowParams.newBuilder().setProductDetailsParamsList(listOf(product)).build())
    }

    fun restore(manual: Boolean) = connect { ok ->
        if (!ok) { if (manual) ui { say(OFFLINE) }; return@connect }
        val all = QueryPurchasesParams.newBuilder().setProductType(BillingClient.ProductType.INAPP).build()
        client.queryPurchasesAsync(all) { r, list ->
            if (r.responseCode != BillingResponseCode.OK) { if (manual) ui { say(OFFLINE) }; return@queryPurchasesAsync }
            val mine = list.filter { PRODUCT in it.products && it.purchaseState == Purchase.PurchaseState.PURCHASED }
            mine.forEach(::confirm)
            own(mine.isNotEmpty())
            if (manual) ui { say(if (mine.isEmpty()) "This Google account has no Supporter purchase." else "Supporter is restored. Thank you!") }
        }
    }

    override fun onPurchasesUpdated(r: BillingResult, list: MutableList<Purchase>?) {
        when (r.responseCode) {
            BillingResponseCode.OK -> for (p in list.orEmpty().filter { PRODUCT in it.products }) {
                if (p.purchaseState == Purchase.PurchaseState.PENDING) ui { say("The payment is pending. Supporter starts when Google Play confirms it.") }
                else if (p.purchaseState == Purchase.PurchaseState.PURCHASED) { confirm(p); own(true); ui { say("Thank you! Your new colours are ready.") } }
            }
            BillingResponseCode.USER_CANCELED -> ui { say("Purchase cancelled.") }
            BillingResponseCode.ITEM_ALREADY_OWNED -> restore(true)
            else -> ui { say("The purchase failed. Nothing was charged.") }
        }
    }

    /** Google Play gives the money back when an app does not confirm a purchase. */
    private fun confirm(p: Purchase) {
        if (!p.isAcknowledged) client.acknowledgePurchase(AcknowledgePurchaseParams.newBuilder().setPurchaseToken(p.purchaseToken).build()) {}
    }

    /** [asked]: the user pressed "Rate"; otherwise Play decides whether its card shows. */
    fun rate(asked: Boolean) {
        if (asked) {
            val page = Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/store/apps/details?id=${act.packageName}"))
            runCatching { act.startActivity(Intent(page).setPackage("com.android.vending")) }.onFailure { runCatching { act.startActivity(page) } }
            return
        }
        val reviews = ReviewManagerFactory.create(act)
        reviews.requestReviewFlow().addOnCompleteListener { if (it.isSuccessful && !act.isFinishing) reviews.launchReviewFlow(act, it.result) }
    }

    fun close() = client.endConnection()

    private companion object {
        const val PRODUCT = "doomscroll_supporter"
        const val OFFLINE = "Google Play does not answer. Try again later."
    }
}
